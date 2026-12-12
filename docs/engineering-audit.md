# FolderPainter Phase 0 Engineering Audit

- **Repository:** `sizwinz/FolderPainter` (`https://github.com/sizwinz/FolderPainter`)
- **Audited Commit:** `e49ebbb57e42f7df0565375907520f0e5c264c8c` (`main`, tag `v0.2.5`)
- **Working Tree at Audit Start:** Clean (`nothing to commit, working tree clean`)
- **Audit Date:** 2026-12-10
- **Scope:** Full static, build, test, packaging, dependency, licensing, PR #1, and Windows shell integration audit prior to architectural refactoring. No application source code was modified during this phase.

---

## 1. Executive Summary

FolderPainter `v0.2.5` is a Tauri 2 + Rust + React 19 + TypeScript desktop application for customizing Windows folder icons, supplemented by a headless CLI mode, classic per-user `HKCU` File Explorer cascading verbs, and a standalone Rust COM `IExplorerCommand` DLL packaged as a Sparse MSIX for Windows 11 top-level context menus.

The core happy path (single-folder icon application via `SHGetSetFolderCustomSettings`, `desktop.ini` updates, and `SHChangeNotify` + `IShellWindows` refresh) works in controlled scenarios and compiles cleanly (`npm run build` passes; `42/42` main crate unit tests and `6/6` shell-ext unit tests pass). However, the codebase exhibits **critical architectural, data-integrity, security, packaging, and IP/licensing liabilities** that must be addressed before major feature expansion:

1. **Recursive Undo Data Loss (Critical):** `UndoEntry` captures only the root folder's previous icon and re-applies or wipes icons uniformly across all current child directories during undo/redo, permanently destroying distinct child icons and mutating newly created folders.
2. **Partial-Failure & Silent-Error Corruption (High):** Recursive tree operations mutate folders sequentially without rollback and abort before pushing history; `undo_last`, `redo_last`, `undo_specific`, and headless CLI `--context-apply` / `--context-restore` commit stack changes first and discard filesystem errors with `let _ =` or `.is_ok()`.
3. **Broken Windows 11 MSIX Packaging & Unsigned Fallback (Critical):** A PowerShell regex bug in `src-tauri/scripts/build-context-menu.ps1` (`[regex]::Replace(..., 1)` passing `RegexOptions.IgnoreCase` instead of a replacement limit) corrupts `<TargetDeviceFamily MinVersion="10.0.19041.0">` to `MinVersion="0.2.5.0"` inside staged `AppxManifest.xml` and `FolderPainterShell.msix`. Additionally, `FolderPainterShell.msix` is unsigned (`SignatureType: None`), causing the UAC certificate-trust flow to fail with `NO_CERT` when Windows Developer Mode is off.
4. **Proprietary Assets & Unlicensed External API Dependency (Critical Legal/Operational Risk):** All 13 bundled preset `.ico` files in `src-tauri/assets/windows11_folders/` are byte-for-byte identical (verified by SHA-256) to proprietary binaries in `FolderIco`, yet the repository is licensed under MIT without third-party asset notices. Furthermore, the primary Icon Library and online Sticker catalogs rely entirely on unauthenticated, unversioned requests to `https://api.folderico.com/v1/...`.
5. **Broken Native Drag-and-Drop (High):** `App.tsx` and `CustomIconTab.tsx` rely on Electron-style `e.dataTransfer.files[0].path` instead of Tauri 2's `getCurrentWebview().onDragDropEvent(...)`.
6. **Security Exposure (High):** `tauri.conf.json` sets `"csp": null`, and `download_and_convert_icon` / `generate_designed_icon` fetch arbitrary caller-supplied `http://` and `https://` URLs with no domain allowlist, SSRF protections, or explicit byte/dimension caps.
7. **Fragile `desktop.ini` & Shell Attribute Handling (High):** Non-UTF-8 (`UTF-16 LE` BOM / `CP_ACP`) `desktop.ini` files created by Windows are corrupted by `fs::read_to_string` + `String::from_utf8_lossy`, paths containing commas are truncated by `.split(',')`, environment variables (`%SystemRoot%`) are not expanded for previewing, and restoring a folder clears `FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY` even when `[ViewState]` or `LocalizedResourceName` remain.
8. **Storage & Install Directory Collision (High):** NSIS `installMode: "currentUser"` installs binaries into `%LOCALAPPDATA%\FolderPainter\`, the same root where runtime data (`history.json`, `settings.json`, `icons/`, `custom_icons/`, `library_icons/`, `cache/`, `context_menu/`) is stored. Meanwhile, the WiX `.msi` installer lacks context-menu install/uninstall hooks entirely.

---

## 2. Current Architecture and Data Flow

### 2.1 High-Level Component Topology

```text
+-------------------------------------------------------------------------+
| React 19 Frontend (Vite 8 + Tailwind CSS v4, WebView2)                  |
|  - App.tsx (Sidebar preview/actions, header tabs, History & CtxModals)  |
|  - Tabs: IconLibraryTab | IconGrid + ColorWheel | IconDesignerTab |     |
|          CustomIconTab                                                  |
|  - Hooks: useFolderIcon, useTheme, useUpdater                           |
|  - IPC Wrapper: src/lib/invoke.ts                                       |
+------------------------------------+------------------------------------+
                                     | Tauri 2 IPC (invoke / listen)
+------------------------------------v------------------------------------+
| Rust Backend (src-tauri/src/lib.rs - folderpainter.exe)                 |
|  - Pre-GUI CLI Dispatch (src-tauri/src/cli.rs)                          |
|  - Plugins: single-instance, process, updater, opener, dialog           |
|  - State: Mutex<UndoManager>, LaunchFolderState                         |
|  - Commands: folder_icon, undo, color_icons, icon_convert,              |
|              icon_designer, icon_library, icon_repair, context_menu,    |
|              window_theme, (nsis_assets test-only)                      |
|  - Win32 Shell Layer: shell/{desktop_ini, attributes, notify}.rs        |
+------------------------------------+------------------------------------+
                                     |
        +----------------------------+----------------------------+
        |                                                         |
        v                                                         v
+-------------------------------+       +---------------------------------+
| Local Storage (%LOCALAPPDATA% |       | Windows File Explorer Integration|
| \FolderPainter\)              |       |  - Classic: HKCU\Software\Classes|
|  - history.json (Undo/Redo)   |       |    Directory[\Background]\shell |
|  - settings.json (Ctx prefs)  |       |  - Win11 Modern: Sparse MSIX    |
|  - icons\ / custom_icons\     |       |    FolderPainterContextMenu +     |
|  - library_icons\ / cache\    |       |    folderpainter_shell_ext.dll  |
|  - context_menu\{icons,pkg,   |       |    (IExplorerCommand COM Server)|
|    menu.json}                 |       +---------------------------------+
+-------------------------------+
```

### 2.2 Complete Icon Lifecycle

1. **Creation, Download, or Import:**
   - **Color Presets & HSL (`color_icons.rs`):** `list_preset_colors()` returns 13 hardcoded presets. `generate_color_icon(h, s, l)` either writes embedded `DEFAULT_WINDOWS_FOLDER_PNG` (re-encoded to multi-res ICO), returns an embedded FolderIco `.ico` matched by integer HSL tolerance in `get_authentic_preset()`, or pixel-tints `DEFAULT_WINDOWS_FOLDER_PNG` via `tint_windows_folder()`. Saved to `%LOCALAPPDATA%\FolderPainter\icons\folder_v2_h{h}_s{s}_l{l}.ico`.
   - **Online Library (`icon_library.rs`):** `fetch_collections()` and `fetch_icons()` query `https://api.folderico.com/v1/icons/windows/win11/*` and cache JSON for 24h in `%LOCALAPPDATA%\FolderPainter\cache\`. Thumbnails are cached in the browser Cache API (`folderpainter-icons-v1`) and in-memory `Map` (`CachedIconImage.tsx`). Selecting an icon calls `download_and_convert_icon(url)`, downloading bytes via `ureq`, aspect-fitting to 256x256, encoding a 4-size (`256, 48, 32, 16`) PNG-compressed ICO (`encode_multi_res_ico`), and caching at `%LOCALAPPDATA%\FolderPainter\library_icons\lib_{fnv1_hash}.ico`.
   - **Icon Designer (`IconDesignerTab.tsx` + `icon_designer.rs`):** Composes base folder tint + optional masked cover image (file path, data URL, or HTTP/HTTPS URL) + optional sticker (Emoji rendered to 256x256 PNG via `<canvas>`, Lucide SVG rasterized via offscreen `XMLSerializer` -> `Image` -> `<canvas>`, uploaded image, or online sticker URL). Sends `DesignOptions` to `generate_designed_icon()`, which composites on CPU in Rust and writes `%LOCALAPPDATA%\FolderPainter\icons\design_v2_{fnv1a_hash}.ico`.
   - **Custom Image Import (`CustomIconTab.tsx` + `icon_convert.rs`):** Opens a file dialog (`png`, `jpg`, `jpeg`, `bmp`, `webp`, `ico`) and invokes `convert_image_to_icon(image_path)`. Decodes via `image::open`, centers onto 256x256 RGBA canvas, and writes `%LOCALAPPDATA%\FolderPainter\custom_icons\{stem}_{timestamp_hex}.ico`.
2. **Application (`folder_icon.rs`, `undo.rs`, `cli.rs`, `shell/*`):**
   - **GUI path:** Calls `apply_icon_tracked(folder_path, icon_path, recursive)`. Reads root `get_current_icon()`, traverses directories via `collect_directories()`, and for each directory calls `desktop_ini::write_icon_resource()` + `attributes::set_folder_system()` + `notify::refresh_folder[_lightweight]()`. Then pushes one `UndoEntry` onto `UndoManager` (capped at 50 entries) and saves `history.json`.
   - **Headless CLI path:** Explorer invokes `folderpainter.exe --context-apply <preset_id> <folders...>`. Pre-WebView2 code in `lib.rs:35-43` parses args, calls `generate_color_icon()`, loops over `folders` with `apply_icon_tree(folder, &icon_path, false)`, pushes an `UndoEntry` per folder, and exits before initializing Tauri.
   - **Win32 Shell Write (`desktop_ini.rs` + `attributes.rs` + `notify.rs`):**
     - `write_icon_resource` clears attributes via `prepare_file_for_write`, strips legacy `IconFile=`/`IconIndex=` keys if UTF-8 readable, calls `SHGetSetFolderCustomSettings` (`FCSM_ICONFILE`, `FCS_FORCEWRITE`), and applies `FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM` to `desktop.ini`. Falls back to manual INI text editing if the Shell API fails.
     - `set_folder_system` adds `FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY` to the directory.
     - `refresh_folder` updates `desktop.ini` and directory timestamps (`SetFileTime`), emits synchronous `SHCNF_FLUSH` PIDL `SHChangeNotify` events (`SHCNE_UPDATEITEM`, `SHCNE_ATTRIBUTES`, `SHCNE_UPDATEDIR`), warms `SHGetFileInfoW`, and iterates `IShellWindows` to call `IShellView::Refresh` / `IWebBrowserApp::Refresh` on matching Explorer windows.
3. **Persistence & Inspection:**
   - Applied icons persist via `<folder>\desktop.ini` pointing to absolute paths inside `%LOCALAPPDATA%\FolderPainter\{icons,custom_icons,library_icons}\`.
   - `get_folder_current_icon_preview` reads `desktop.ini`, strips `,index` and quotes, resolves relative paths against `folder`, opens the target image via `image::open`, and returns a base64 PNG data URL (or default folder PNG if missing/unreadable).
4. **Restoration, Undo, and Redo:**
   - `restore_icon_tracked` / `--context-restore` calls `restore_icon_tree`, which runs `desktop_ini::remove_icon_resource` (`SHGetSetFolderCustomSettings(..., None)` + text strip; deletes `desktop.ini` if empty or only `[.ShellClassInfo]` remains) and `attributes::clear_folder_system`.
   - `undo_last`, `redo_last`, and `undo_specific` sync `history.json` by `mtime`, pop/move the `UndoEntry`, and invoke `apply_icon_tree` or `restore_icon_tree` + `broadcast_icon_repair`.
5. **Deletion / Cache Cleanup:**
   - `clear_icon_cache` deletes `%LOCALAPPDATA%\FolderPainter\cache\` (catalog JSON only) and frontend clears `caches.delete("folderpainter-icons-v1")`.
   - Downloaded `.ico` files in `library_icons/`, `icons/`, and `custom_icons/` are never garbage-collected or reference-counted. Uninstalling or deleting AppData breaks all active folder icons referencing those `.ico` paths.

### 2.3 Frontend-to-Backend Tauri IPC Command Trace

| # | Backend Command (`lib.rs`) | Location | Mode | Frontend Wrapper (`src/lib/invoke.ts`) | Callers | Status / Issues |
|---|---|---|---|---|---|---|
| 1 | `apply_icon` | `folder_icon.rs:26` | sync | None | None | **Dead command** (bypassed by `apply_icon_tracked`) |
| 2 | `restore_icon` | `folder_icon.rs:52` | sync | None | None | **Dead command** (bypassed by `restore_icon_tracked`) |
| 3 | `get_current_icon` | `folder_icon.rs:70` | sync | `getCurrentIcon` | None in UI | **Unused by UI** (used internally by `undo.rs` & `cli.rs`) |
| 4 | `get_folder_current_icon_preview` | `folder_icon.rs:80` | sync | `getFolderCurrentIconPreview` | `useFolderIcon.ts:68` | Sync; fails on `.dll`/env-var icons and comma paths |
| 5 | `list_preset_colors` | `color_icons.rs:17` | sync | `listPresetColors` | `IconGrid.tsx:143` | Desynced from `IconDesignerTab` presets |
| 6 | `generate_color_icon` | `color_icons.rs:244` | sync | `generateColorIcon` | `IconGrid.tsx:156`, `ColorWheel.tsx:60` | Sync image resize/ICO encode on UI thread |
| 7 | `get_default_folder_preview` | `color_icons.rs:238` | sync | `getDefaultFolderPreview` | `useFolderIcon.ts` | Re-encodes static embedded PNG to base64 on every call |
| 8 | `convert_image_to_icon` | `icon_convert.rs:15` | sync | `convertImageToIcon` | `CustomIconTab.tsx:17` | Sync CPU work; UI hides errors and omits `.ico` in copy |
| 9 | `get_icon_preview_data_url` | `icon_convert.rs:85` | sync | `getIconPreviewDataUrl` | `useFolderIcon.ts:184`, `IconDesignerTab.tsx:554,578` | Sync file decode + PNG encode |
| 10 | `apply_icon_tracked` | `undo.rs:264` | sync | `applyIcon` | `useFolderIcon.ts:229` | Blocks IPC on recursive tree; records root state only |
| 11 | `restore_icon_tracked` | `undo.rs:285` | sync | `restoreIcon` | `useFolderIcon.ts:259` | Blocks IPC on recursive tree; records root state only |
| 12 | `undo_last` | `undo.rs:305` | sync | `undoLast` | `useFolderIcon.ts:292` | Discards apply/restore errors; mutates stack first |
| 13 | `redo_last` | `undo.rs:325` | sync | `redoLast` | `useFolderIcon.ts:319` | Discards apply/restore errors; mutates stack first |
| 14 | `undo_specific` | `undo.rs:345` | sync | `undoSpecific` | `useFolderIcon.ts:346` | Discards apply/restore errors; ID collisions possible |
| 15 | `get_undo_state` | `undo.rs:368` | sync | `getUndoState` | `useFolderIcon.ts:59` | Serializes up to 50 inline base64 PNG previews |
| 16 | `fetch_collections` | `icon_library.rs:62` | sync | `fetchCollections` | `IconLibraryTab.tsx:94` | Sync 6s HTTP timeout blocks command thread |
| 17 | `fetch_icons` | `icon_library.rs:180` | sync | `fetchIcons` | `IconLibraryTab.tsx` (4 sites) | Sync 6s HTTP timeout; ignores `collectionId` |
| 18 | `fetch_sticker_collections` | `icon_library.rs:92` | sync | `fetchStickerCollections` | `IconDesignerTab.tsx:493` | Sync 6s HTTP timeout |
| 19 | `fetch_stickers` | `icon_library.rs:122` | sync | `fetchStickers` | `IconDesignerTab.tsx:504,529` | Sync 6s HTTP timeout |
| 20 | `download_and_convert_icon` | `icon_library.rs:239` | sync | `downloadAndConvertIcon` | `useFolderIcon.ts:182` | Sync HTTP fetch + unvalidated URL + no byte cap |
| 21 | `clear_icon_cache` | `icon_library.rs:409` | sync | `clearIconCache` | `IconLibraryTab.tsx:281` | Deletes `cache/` JSON only; leaves `library_icons/` |
| 22 | `repair_icon_cache` | `icon_repair.rs:5` | sync | `repairIconCache` | `App.tsx:108` | Attempts deletion of locked `iconcache*.db` files |
| 23 | `generate_designed_icon` | `icon_designer.rs:115` | sync | `generateDesignedIcon` | `IconDesignerTab.tsx:444` | Sync; unvalidated URLs; preview geometry mismatch |
| 24 | `set_window_theme` | `window_theme.rs:16` | async | `setWindowTheme` | `useTheme.ts:24` | Sets DWM dark mode (`19` & `20`) |
| 25 | `take_launch_folder` | `folder_icon.rs:14` | sync | `takeLaunchFolder` | `useFolderIcon.ts:93` | Race window if second instance arrives pre-mount |
| 26 | `get_context_menu_status` | `context_menu.rs:1138` | async | `getContextMenuStatus` | `App.tsx:55`, `ContextMenuModal.tsx:47` | Spawns `powershell.exe` on every status check |
| 27 | `set_context_menu_mode` | `context_menu.rs:1147` | async | `setContextMenuMode` | `ContextMenuModal.tsx:89` | Can partially mutate state on error |

**Tauri Events (`lib.rs` -> `useFolderIcon.ts`):**
- `"open-folder-request"` (`lib.rs:58` -> `useFolderIcon.ts:105`): Sent on second-instance launch with `--folder` or directory argument.
- `"history-updated"` (`lib.rs:83` -> `useFolderIcon.ts:119`): Emitted only on `WindowEvent::Focused(true)` if `history.json` mtime changed.

---

## 3. Investigation of Suspected Issues (1 through 13)

| # | Suspected Issue | Verdict | Severity | Summary of Verification |
|---|---|---|---|---|
| 1 | Recursive undo stores only root's original icon | **Verified Defect** | Critical | `UndoEntry` has single `previous_icon`; `apply_icon_tracked` and `restore_icon_tracked` only snapshot root (`undo.rs:276, 296`). |
| 2 | Partial recursive operations lose history | **Verified Defect** | High | `apply_icon_tree`/`restore_icon_tree` bail out on first subfolder error before `push_action` runs (`folder_icon.rs:147-203`, `undo.rs:277-281`). |
| 3 | Undo, redo, and CLI silently ignore errors | **Verified Defect** | High | `undo_last`/`redo_last`/`undo_specific` pop/save stack before discarding FS errors (`let _ =`, `undo.rs:310-357`). CLI uses `.is_ok()` and ignores errors (`cli.rs:143, 162`). |
| 4 | GUI and CLI overwrite each other's history | **Verified Defect** | High | `sync_from_disk` reduces accidental overwrite, but no cross-process lock prevents TOCTOU races; `id` collides at stack cap 50 (`undo.rs:113, 133`). |
| 5 | Fragile `desktop.ini` encoding, parsing, icon handling | **Verified Defect** | High | `read_to_string`/`from_utf8_lossy` mangles UTF-16 LE BOM files; `split(',')` breaks comma paths; case-sensitive prefixes; no `%ENV%` expansion; clearing folder attrs breaks `[ViewState]`. |
| 6 | Windows junctions, reparse points, recursive traversal | **Verified with Nuance** | High | Rust 1.97 `DirEntry::file_type().is_dir()` empirically returns `false` for NTFS junctions/symlinks, **but** root target follows junctions, non-symlink reparse points (OneDrive/cloud) are traversed, and recursion has no depth/root guard. |
| 7 | ICO importing poorly exposed in UI | **Verified Defect** | Medium | `selectImageDialog()` (`invoke.ts:38`) and Cargo `image` feature (`Cargo.toml:21`) support `.ico`, but `CustomIconTab.tsx:64,91` omits `.ico` from text and always re-encodes instead of preserving native multi-res `.ico`. |
| 8 | FolderIco API dependency and asset licensing | **Verified Defect** | Critical | `api.folderico.com` hardcoded in `icon_library.rs`; all 13 `src-tauri/assets/windows11_folders/*.ico` SHA-256 match proprietary `FolderIco` binaries while repo claims MIT. |
| 9 | Disabled CSP and remote download validation | **Verified Defect** | High | `tauri.conf.json:25` sets `"csp": null`; `download_and_convert_icon` and `generate_designed_icon` accept arbitrary `http://`/`https://` URLs with no allowlist, SSRF checks, or size/dimension caps. |
| 10 | Live network dependencies in automated tests | **Verified Defect** | Medium | `icon_library.rs:455-473` hits `api.folderico.com`; tests also mutate real `%LOCALAPPDATA%` (`icon_repair`, `icon_designer`, `color_icons`, `icon_convert`, `nsis_assets`). |
| 11 | Misleading README claims on offline functionality | **Verified Defect** | Medium | `README.md:36` claims `"Completely offline"`, yet startup checks GitHub Releases, landing tab requires `api.folderico.com`, and claims on IndexedDB / atomic recursion are inaccurate. |
| 12 | Native drag-and-drop reliability | **Verified Defect** | High | `App.tsx:144-150` and `CustomIconTab.tsx:48-54` read non-standard `File.path` instead of Tauri 2 `onDragDropEvent`. Dropping a file on target folder zone can also misassign `selectedFolder`. |
| 13 | Installer, updater, and context-menu lifecycle | **Verified Defect** | Critical | `build-context-menu.ps1:49-54` corrupts `AppxManifest.xml` `MinVersion` to `0.2.5.0`; `FolderPainterShell.msix` is unsigned so UAC cert-trust throws `NO_CERT`; `$INSTDIR` collides with AppData; WiX `.msi` lacks hooks. |

---

## 4. Verified Bugs and Technical Debt

Every item below is directly verified in the repository source, build artifacts, or executed command outputs.

### 4.1 Critical & High Severity Verified Defects

#### BUG-01: Recursive Undo Overwrites Child Folder Icons and Mutates New Folders
- **Location:** `src-tauri/src/commands/undo.rs` (`UndoEntry` L13-29, `apply_icon_tracked` L264-282, `restore_icon_tracked` L285-302, `undo_last` L305-322, `redo_last` L325-342, `undo_specific` L345-365)
- **Details:** `apply_icon_tracked` captures `let prev = folder_icon::get_current_icon(folder_path.clone())?;` only for the root directory before calling `apply_icon_tree(..., is_rec)`. On undo, if `entry.previous_icon` is `None`, `restore_icon_tree(folder, true)` deletes icons on every child directory; if `Some(root_icon)`, `apply_icon_tree(folder, root_icon, true)` overwrites every child directory with the root's previous icon.
- **Reproduction:**
  1. Create `Parent/` (default icon) and `Parent/Child/` with custom icon `Red.ico`.
  2. Select `Parent/`, enable `Apply to all subfolders`, and apply `Blue.ico`.
  3. Click `Undo`.
  4. Observe `Parent/Child/` is reset to the default Windows icon instead of `Red.ico`.
- **Severity & User Impact:** **Critical.** Irreversible loss of per-folder custom icon organization across subtrees.

#### BUG-02: Partial Recursive Failures Leave Unrecorded Mutations on Disk
- **Location:** `src-tauri/src/commands/folder_icon.rs` (`apply_icon_tree` L147-174, `restore_icon_tree` L176-203); `src-tauri/src/commands/undo.rs` (L277-281, L297-301)
- **Details:** `apply_icon_tree` and `restore_icon_tree` mutate directories in a `for dir in &all_dirs` loop and short-circuit on the first `?` error. `apply_icon_tracked` / `restore_icon_tracked` only call `manager.push_action` after the `?` succeeds. Furthermore, if `write_icon_resource` succeeds on a folder and `set_folder_system` fails (L155-158), `desktop.ini` is left behind.
- **Severity & User Impact:** **High.** If directory 42 of 100 denies write permission, 41 folders are permanently changed with zero undo history and no partial-failure summary.

#### BUG-03: Undo, Redo, and CLI Operations Silently Swallow Errors and Desync History
- **Location:** `src-tauri/src/commands/undo.rs` (L64, L153, L160, L172, L183, L310-314, L330-334, L353-357); `src-tauri/src/cli.rs` (L137-166); `src-tauri/src/lib.rs` (L36-42)
- **Details:**
  - `undo_last`, `redo_last`, and `undo_specific` pop/move the `UndoEntry` and call `self.save()` **before** touching the filesystem, then ignore the result of `apply_icon_tree` / `restore_icon_tree` via `let _ =`. Even if the target folder is locked, permissions fail, or the referenced `.ico` in cache was deleted, the backend returns `Ok(Some(entry))` and the frontend displays `"Reverted icon change..."`.
  - `UndoManager::save()` errors are ignored with `let _ = self.save();`.
  - `cli.rs` silently skips missing directories and ignores `apply_icon_tree` / `restore_icon_tree` errors (`if ... .is_ok()`). In `lib.rs:38-41`, `Err(err)` prints to stderr (dropped under `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`) and returns normally (exit code 0) instead of non-zero exit code.
- **Severity & User Impact:** **High.** Silent data inconsistency; users believe undo/redo or context-menu clicks succeeded when folders did not change.

#### BUG-04: History Race Condition, `id` Collision at Cap 50, and Stale Side-by-Side Sync
- **Location:** `src-tauri/src/commands/undo.rs` (L68-154, L212-237); `src-tauri/src/lib.rs` (L78-87)
- **Details:**
  - **Entry ID Collision (`undo.rs:133`):** `let id = format!("{}_{}", timestamp, self.undo_stack.len() + 1);`. When `undo_stack.len() >= 50`, L114 removes index 0 (`len` becomes 49), so `self.undo_stack.len() + 1` is always `50`. Two headless CLI multi-folder operations (or two fast GUI actions) within the same 1-second timestamp produce duplicate `id`s (`<ts>_50`). `undo_specific` (`undo.rs:169`) then targets only the first match.
  - **TOCTOU Cross-Process Race:** No OS file lock guards the read-modify-write cycle of `history.json` between GUI and Explorer-spawned CLI processes, and `fs::rename(&tmp_path, &path)` (`undo.rs:229`) has no retry for transient Windows sharing violations when another process reads `history.json`.
  - **Heavy `history.json` Serialization:** `UndoEntry` embeds base64 `preview_data_url` directly inside `history.json`. Observed on local disk: 13 entries occupy **503,086 bytes** (~39.5 KB per entry), projecting to ~2 MB at 50 entries rewritten on every headless CLI invocation.
  - **Focus-Only Refresh (`lib.rs:79-86`):** An open, visible, unfocused GUI does not sync CLI history changes until focused.
- **Severity & User Impact:** **High.** Multi-folder context-menu actions in the same second get colliding IDs; concurrent updates risk lost history; large JSON writes degrade headless CLI latency.

#### BUG-05: Fragile `desktop.ini` Encoding, Comma Parsing, and Attribute Restoration
- **Location:** `src-tauri/src/shell/desktop_ini.rs` (L41-253); `src-tauri/src/commands/folder_icon.rs` (L61, L86-113, L186); `src-tauri/src/shell/attributes.rs` (L37-57)
- **Details:**
  - **UTF-16 LE / ANSI Corruption:** `read_icon_resource` (L47-53), `strip_legacy_icon_file_keys` (L82), `write_icon_resource` (L126-135), and `remove_icon_resource` (L204-210) call `fs::read_to_string` and fall back to `String::from_utf8_lossy`. Windows Explorer and `SHGetSetFolderCustomSettings` write `desktop.ini` in UTF-16 LE BOM (`0xFF 0xFE`) when localized or Unicode paths exist. `from_utf8_lossy` injects `\0` between every ASCII byte, breaking section/key matching and corrupting `[ViewState]` / `LocalizedResourceName` on write-back.
  - **Comma Truncation:** `read_icon_resource` (L65) and `get_folder_current_icon_preview` (L88) use `.split(',').next()`, truncating paths containing commas (e.g., `C:\Users\Smith, Jane\icon.ico,0` becomes `C:\Users\Smith`).
  - **Case Sensitivity & Quotes:** `strip_prefix("IconResource=")` / `strip_prefix("IconFile=")` fail on `iconresource=` or whitespace around `=`; `read_icon_resource` leaves surrounding quotes while `get_folder_current_icon_preview` strips them.
  - **No Environment Variable Expansion or Resource Index Extraction:** Standard Windows icons like `IconResource=%SystemRoot%\System32\shell32.dll,235` fail `resolved.exists()` and `image::open()` in `folder_icon.rs:94-102`.
  - **Destructive Attribute Clearing:** `restore_icon` and `restore_icon_tree` unconditionally call `clear_folder_system(folder)` (`attributes.rs:37-57`), stripping `READONLY | SYSTEM` even when `desktop.ini` still exists for `[ViewState]` or `LocalizedResourceName`.
  - **Missing Retry on Sharing Violations:** No retry loop for Windows `ERROR_SHARING_VIOLATION` (32) / `ERROR_LOCK_VIOLATION` (33) when Explorer or antivirus briefly locks `desktop.ini`.
- **Severity & User Impact:** **High.** Can corrupt pre-existing Windows `desktop.ini` metadata, break folders with commas or Unicode paths, and disable localized folder names on restore.

#### BUG-06: `build-context-menu.ps1` Corrupts `AppxManifest.xml` `MinVersion` in `FolderPainterShell.msix`
- **Location:** `src-tauri/scripts/build-context-menu.ps1` (L49-54); verified in `src-tauri/resources/context_menu_bundle/AppxManifest.xml` (L28) and `FolderPainterShell.msix`
- **Details:**
  ```powershell
  $manifestUpdated = [regex]::Replace(
      $manifestRaw,
      'Version="[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+"',
      "Version=`"$appVersion`"",
      1
  )
  ```
  In .NET, `[regex]::Replace(string, pattern, replacement, int)` invokes the `RegexOptions` overload where `1` equals `RegexOptions.IgnoreCase`, **not** a match count of `1`. Because `'Version="..."'` is a suffix substring of `MinVersion="10.0.19041.0"`, the script rewrites `<TargetDeviceFamily MinVersion="10.0.19041.0" .../>` to `MinVersion="0.2.5.0"` inside both the staged `AppxManifest.xml` and the packed `FolderPainterShell.msix` (verified directly on the `v0.2.5` staged archive).
- **Severity & User Impact:** **Critical.** Corrupted OS dependency version in packaged MSIX manifest; can break Store/AppX schema expectations or version gating.

#### BUG-07: Unsigned Sparse MSIX Breaks Non-Developer-Mode Windows 11 Top-Level Activation
- **Location:** `src-tauri/scripts/build-context-menu.ps1` (L98-114); `src-tauri/src/commands/context_menu.rs` (L182-242); `src-tauri/resources/context_menu_bundle/FolderPainterShell.msix`
- **Details:** Running `Get-AuthenticodeSignature` on `src-tauri/resources/context_menu_bundle/FolderPainterShell.msix` confirms `Status: NotSigned` (`SignatureType: None`). On machines where Windows Developer Mode is disabled, `enable_win11_modern_package` checks `Get-AuthenticodeSignature` (L184-190); when the user clicks `"Trust Signed Package Certificate (UAC)"` in `ContextMenuModal.tsx:167`, `context_menu.rs:196-206` tries to export `.SignerCertificate` from the unsigned `.msix`, throws `NO_CERT`, and returns the exact same error.
- **Severity & User Impact:** **Critical** for non-developer Windows 11 users. The advertised Windows 11 Top-Level Menu UAC fallback is non-functional in unsigned builds.

#### BUG-08: Native Drag-and-Drop Fails in Tauri 2 WebView2
- **Location:** `src/App.tsx` (L130-151, L260-264); `src/components/CustomIconTab.tsx` (L34-55, L68-73); `src/components/FolderPicker.tsx` (L27-49, dead code)
- **Details:** Both active drop zones use React HTML5 `onDragOver`/`onDrop` and read `(e.dataTransfer.files[0] as unknown as { path?: string }).path`. In Tauri 2 (`dragDropEnabled` defaults to `true`), native drops do not populate Electron's `File.path` property; applications must subscribe to `getCurrentWebview().onDragDropEvent(...)` and hit-test `payload.position` against DOM bounds. Furthermore, `App.tsx` does not verify whether a dropped path is a directory or a regular file, and `useFolderIcon.ts:157-158` sets `selectedFolder` before `loadFolderIcon` checks the path, while `loadFolderIcon` swallows any error.
- **Severity & User Impact:** **High.** Advertised drag-and-drop for folders and custom images does not work in desktop builds.

#### BUG-09: Disabled Content Security Policy and Unvalidated Remote URL Fetching
- **Location:** `src-tauri/tauri.conf.json` (L24-26); `src-tauri/src/commands/icon_library.rs` (L239-258); `src-tauri/src/commands/icon_designer.rs` (L127-149, L224-246)
- **Details:**
  - `"csp": null` disables Content Security Policy in the WebView.
  - `download_and_convert_icon(url)` accepts any URL without verifying `https://` scheme or host allowlist (`static.folderico.com` / `api.folderico.com`).
  - `generate_designed_icon(options)` fetches arbitrary `http://` or `https://` URLs passed in `custom_cover_data_url` or `sticker_data_url` with no scheme restriction, host allowlist, or explicit response byte limit.
  - Neither `convert_image_to_icon` nor `generate_designed_icon` nor `download_and_convert_icon` checks image dimensions prior to full RGBA8 allocation (`image::open` / `load_from_memory`), leaving memory-exhaustion exposure on malformed/oversized images.
- **Severity & User Impact:** **High (Security).** Unrestricted WebView execution surface and local SSRF/arbitrary HTTP fetch primitive via IPC.

#### BUG-10: `IconDesignerTab` Live Preview Geometry and Color Presets Diverge from Compiled `.ico`
- **Location:** `src/components/IconDesignerTab.tsx` (L115-128, L286-313, L346-351); `src-tauri/src/commands/icon_designer.rs` (L256, L290-291); `src-tauri/src/commands/color_icons.rs` (L162-212)
- **Details:**
  1. **Sticker Position & Size Mismatch:** React preview (`IconDesignerTab.tsx:346-351`) renders stickers at size `224 * stickerScale` centered at `(128 + offsetX, 136 + offsetY)`. Rust `.ico` generation (`icon_designer.rs:256, 290-291`) renders stickers at `256 * stickerScale` (14.3% larger) centered at `(128 + offsetX, 154 + offsetY)` (18px lower). What users align in the SVG studio does not match the generated Explorer `.ico`.
  2. **Preset HSL Mismatch:** `IconDesignerTab.tsx:115-128` defines 12 `PRESET_FOLDER_COLORS` whose HSL values do not match `get_authentic_preset()` tolerances in `color_icons.rs:171-209` (e.g., `Navy Blue` `l=0.42` vs Rust `45..=55`; `Emerald` `l=0.34` vs `40..=50`; `Purple` `h=277` vs `280..=295`; `Crimson` `h=334, l=0.38` vs `l=42..=54`; `Graphite` `s=0.19, l=0.27` vs `s<=5, l<=20`). The frontend displays the bundled FolderIco PNG while Rust falls through to procedural tinting.
- **Severity & User Impact:** **High (UX/Fidelity).** WYSIWYG failure in the Icon Designer.

### 4.2 Medium & Low Severity Verified Defects

#### BUG-11: Broken Collection Filtering & Search Interaction in `IconLibraryTab` and `IconDesignerTab`
- **Location:** `src/components/IconLibraryTab.tsx` (L124-243, L366-383); `src/components/IconDesignerTab.tsx` (L705-715)
- **Details:**
  - `fetch_icons(offset, limit, query)` (`icon_library.rs:180`) does not support `collectionId` (unlike `fetch_stickers`), so choosing any of the 114 collections in `IconLibraryTab` filters only the 100 icons currently loaded in `allKnownIconsMap` rather than querying that collection from the backend.
  - `IconDesignerTab.tsx:713` filters offline Unicode emojis solely by category name (`cat.name.toLowerCase().includes(q)`), so searching `"cat"`, `"rocket"`, or `"star"` matches zero Unicode emojis.
- **Severity & User Impact:** **Medium.** Collection dropdown appears mostly empty; offline emoji search fails on emoji meanings.

#### BUG-12: `CustomIconTab` Hides `.ico` Support in UI Copy and Re-encodes `.ico` Lossily
- **Location:** `src/components/CustomIconTab.tsx` (L20-21, L64, L91); `src/lib/invoke.ts` (L38); `src-tauri/src/commands/icon_convert.rs` (L21-45)
- **Details:** `selectImageDialog()` allows `*.ico` and Cargo enables `image`'s `ico` feature, but `CustomIconTab.tsx` copy mentions only PNG, JPG, BMP, WebP. When a user imports an `.ico`, `convert_image_to_icon` decodes one entry and resizes it to 256x256, degrading multi-size pixel-art `.ico` files. Furthermore, conversion errors are only logged to `console.error` (L21).
- **Severity & User Impact:** **Medium.** Discoverability gap, silent import failures, and avoidable quality loss on existing `.ico` files.

#### BUG-13: Install Directory (`$INSTDIR`) Collides with User AppData Directory & WiX Lacks Hooks
- **Location:** `src-tauri/tauri.conf.json` (L30, L43-50); `src-tauri/windows/hooks.nsh` (L1-9); `src-tauri/src/commands/context_menu.rs` (L370-384, L938-1001)
- **Details:**
  - Because `installMode` is `"currentUser"` and `productName` is `"FolderPainter"`, NSIS `$INSTDIR` resolves to `%LOCALAPPDATA%\FolderPainter\`. Every Rust command using `dirs::data_local_dir()?.join("FolderPainter")` writes runtime state (`history.json`, `settings.json`, `icons/`, `custom_icons/`, `library_icons/`, `cache/`, `context_menu/`) directly into `$INSTDIR` alongside `folderpainter.exe`, `uninstall.exe`, and `context_menu_bundle/`. (Verify: observed directly on this machine in `C:\Users\Sahaj33\AppData\Local\FolderPainter\`).
  - `tauri.conf.json` builds both NSIS and WiX (`"targets": "all"`), and `v0.2.5` releases distribute `FolderPainter_0.2.5_x64_en-US.msi`, yet WiX has no custom actions for post-install registration or pre-uninstall cleanup. Uninstalling the `.msi` leaves orphaned `HKCU` registry entries and Sparse MSIX registrations pointing at a deleted executable.
  - During silent upgrade via NSIS, if `enable_win11_modern_package` fails temporarily (L946-964), `register_classic_cli_if_allowed` overwrites `settings.preferred_mode = "classic"`.
  - `uninstall_cleanup_cli` (`context_menu.rs:990-995`) rewrites `settings.json` back to `"classic"` before deleting `context_menu/`, leaving `settings.json` and orphaned icon/cache artifacts behind.
- **Severity & User Impact:** **High.** Broken uninstall cleanup on `.msi`, risky coupling between install binaries and user icon assets, and silent loss of Win11 Modern preference on transient upgrade errors.

#### BUG-14: Live Network & Host-Side-Effect Unit Tests
- **Location:** `src-tauri/src/commands/icon_library.rs` (L455-473); `src-tauri/src/commands/icon_repair.rs` (L43-47); `src-tauri/src/commands/icon_designer.rs` (L352-456); `src-tauri/src/commands/color_icons.rs` (L618-677); `src-tauri/src/commands/icon_convert.rs` (L116-148); `src-tauri/src/commands/nsis_assets.rs` (L156-165)
- **Details:** `test_fetch_collections_returns_valid_catalog` and `test_fetch_sticker_collections_returns_valid_catalog` hit live `api.folderico.com` endpoints and write to real AppData cache. `test_repair_icon_cache_executes` deletes real `IconCache.db` / `thumbcache*` databases and broadcasts `SHCNE_ASSOCCHANGED`. `icon_designer`, `color_icons`, and `icon_convert` write artifacts into real `%LOCALAPPDATA%\FolderPainter\` (`icon_designer` leaves them behind). `nsis_assets` references hardcoded `C:\Users\Sahaj33\Downloads\Folder Paintbrush Icon.png`.
- **Severity & User Impact:** **Medium.** Offline CI runs fail; tests mutate developer AppData state.

#### BUG-15: Unhandled Frontend Errors, Dead Code, and Accessibility Gaps
- **Location:**
  - Silent error handling in `IconGrid.tsx:155-164`, `ColorWheel.tsx:59-68`, `IconDesignerTab.tsx:448-449,567-568,584-585`, `IconLibraryTab.tsx:98-100,115-117,184-186`, `useFolderIcon.ts:58-63,78-82`.
  - History modal (`App.tsx:721-832`) lacks `Escape` dismissal, backdrop click-to-close, and dialog focus trapping.
  - Context menu startup sync (`lib.rs:69-75`) runs unawaited in a detached thread concurrently with `get_context_menu_status` / `set_context_menu_mode` with no mutex synchronization.
  - Single-instance launch race (`lib.rs:51-60` + `useFolderIcon.ts:93-117`): if a second instance sends `--folder` before React registers `listen("open-folder-request")`, the event is dropped.
  - `ContextMenuModal` & `lib.rs` spawns `powershell.exe` on every startup (`apply_startup_context_menu_sync`) and every status query (`get_context_menu_status`), adding latency and AV heuristics friction.
- **Severity & User Impact:** **Medium.**

#### BUG-16: Misleading Documentation Claims in `README.md`
- **Location:** `README.md` (L36, L49, L65, L113-131, L169)
- **Details:** Claims `"Completely offline"` (false: startup hits GitHub Releases updater; default `Icon Library` and Sticker catalog query `api.folderico.com`), `"IndexedDB"` (code uses browser Cache API), `"single atomic action"` (no transaction/rollback), and omits `cli.rs`, `context_menu.rs`, `shell-ext/`, `msix/` while citing `FolderPainter_0.1.0_x64-setup.exe`.
- **Severity & User Impact:** **Medium (Trust & Expectations).**

---

## 5. Potential Risks (Require Runtime Verification, Not Directly Observed Failing)

The following items are architectural risks identified by inspection that were not triggered in a live Explorer/MSIX install test during this read-only audit:

1. **Sparse MSIX `Executable="folderpainter.exe"` Validation (`src-tauri/msix/AppxManifest.xml:43`):** `ExternalLocation` points to `%LOCALAPPDATA%\FolderPainter\context_menu\pkg\<version>\`, which contains `folderpainter_shell_ext.dll`, `AppxManifest.xml`, `Assets\`, and `FolderPainterShell.msix`, **not** `folderpainter.exe` (which resides in `$INSTDIR`). On stricter Windows 11 builds or non-DevMode signed MSIX installs, `Add-AppxPackage` may validate or warn if `Executable` is missing under `ExternalLocation`.
2. **Non-Symlink Windows Reparse Points & Unbounded Recursion (`src-tauri/src/commands/folder_icon.rs:123-145`):** We empirically verified on Rust `1.97.1` that `DirEntry::file_type().is_dir()` returns `false` for NTFS junctions (`mklink /J`, `attrs=0x410`). However:
   - Selecting a junction directly as the root `folder_path` follows the reparse point via `folder.exists() && folder.is_dir()`.
   - Cloud-file/OneDrive placeholders (`IO_REPARSE_TAG_CLOUD*`), dedup, and custom directory reparse points may report `file_type.is_dir() == true` despite having `FILE_ATTRIBUTE_REPARSE_POINT`.
   - `collect_directories` has no depth limit, directory count limit, or guard against drive roots (`C:\`) / OS directories (`C:\Windows`), risking stack overflow or massive Explorer notification storms.
3. **COM DLL Export Linkage & `OutRef` Transmute (`src-tauri/shell-ext/src/lib.rs:76-105`, `commands.rs:640-641`):** `cargo test` emits MSVC `LNK4104: export of symbol 'DllCanUnloadNow' should be PRIVATE` and `DllGetClassObject` should be PRIVATE (missing `.def` file with `PRIVATE` keyword). `CommandEnumerator_Impl::Next` uses `core::mem::transmute(puicommand)` from `OutRef<'_, IExplorerCommand>` to `*mut *mut c_void`, which relies on layout parity across `windows` crate upgrades.
4. **COM DLL Hot-Read of `menu.json` (`src-tauri/shell-ext/src/commands.rs:70-75`):** `load_manifest()` reads and parses `menu.json` up to 4 times per right-click (`GetTitle`, `GetIcon`, `GetState`, `EnumSubCommands`), and `set_context_menu_mode` / `provision_context_menu_files` overwrites `menu.json` with non-atomic `fs::write`.
5. **Release Minisign Key Co-located in Repo Tree (`src-tauri/updater.key`):** While properly gitignored (`git ls-files` confirms it is untracked), keeping the private updater signing key inside `src-tauri/` increases risk of accidental inclusion in archives or backups.
6. **MSIX Package Name / Publisher Collision & `RunHiddenPowerShell` PATH Lookup:** `Command::new("powershell")` resolves via `PATH` rather than `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`.

---

## 6. Duplicated Logic, Dead Code, Unused Dependencies, and Inconsistencies

### 6.1 Dead Code & Unused Assets
- **Frontend Dead Components & Styles:**
  - `src/components/ActionBar.tsx` (132 lines) - legacy v0.1 component, zero imports.
  - `src/components/FolderPicker.tsx` (112 lines) - legacy v0.1 component, zero imports.
  - `src/components/Sidebar.tsx` (93 lines) - legacy v0.1 component, zero imports.
  - `src/App.css` (116 lines) - unused Vite template CSS.
  - `src/assets/react.svg`, `public/vite.svg`, `public/tauri.svg` (`index.html:5` uses `/vite.svg`).
  - `src/lib/types.ts:111` (`TabType`) and `src/lib/invoke.ts:158` (`getCurrentIcon` unused in UI).
- **Backend Dead / Misplaced Modules:**
  - `src-tauri/src/commands/folder_icon.rs`: `apply_icon` (L26) and `restore_icon` (L52) are registered in `generate_handler!` but never invoked by the frontend (`apply_icon_tracked` / `restore_icon_tracked` are used instead).
  - `src-tauri/src/commands/color_icons.rs:442`: `render_folder_canvas` is only called in unit tests.
  - `src-tauri/src/commands/nsis_assets.rs` (166 lines): offline build-asset helper compiled into the production library; only exercised by `#[test]`.
  - **Duplicate PNG Assets:** All 14 folder PNGs (`windows_default_folder.png` + 13 `windows11_folders/*.png`) exist as identical SHA-256 duplicates in both `src/assets/` (bundled into `dist/`) and `src-tauri/assets/` (embedded in the Rust binary). `docs/logo.png` and `src/assets/logo.png` (989,968 bytes each) are also unoptimized duplicates (`logo.png` accounts for ~990 KB of `dist/`).

### 6.2 Duplicated Logic
- **Preset Definitions & CSS Tint Math:** Duplicated across `color_icons.rs` (13 presets), `IconGrid.tsx` (`FOLDER_COLOR_MAP`, `hexToFilter`), and `IconDesignerTab.tsx` (12 mismatched `PRESET_FOLDER_COLORS`, duplicate `folderBaseImage` / filter math).
- **Hash Function Divergence:** `icon_designer.rs:60-67` implements FNV-1a (`xor` then `mul`), while `icon_library.rs:315-322` implements FNV-1 (`mul` then `xor`).
- **Image Fetch / Base64 / Resize / Alpha Composite:** `icon_designer.rs` duplicates image-loading blocks (L120-152 vs L217-249) and alpha-blending loops (L189-208 vs L300-319); `icon_convert.rs` and `icon_library.rs` duplicate aspect-fit 256x256 Lanczos3 resizing.
- **Data Directory Resolution:** `dirs::data_local_dir()...join("FolderPainter")` is repeated across `undo.rs`, `color_icons.rs`, `icon_convert.rs`, `icon_library.rs`, `context_menu.rs`.
- **Shell Refresh Redundancy:** `undo_last`, `redo_last`, and `undo_specific` call `notify::refresh_folder(folder)` even though `apply_icon_tree`/`restore_icon_tree` already called it, and then also fire `SHCNE_ASSOCCHANGED` (`broadcast_icon_repair()`).

### 6.3 Unused / Redundant Dependencies & Config Inconsistencies
- `src-tauri/Cargo.toml`:
  - `Win32_Security` (L33) is unused in `src-tauri/src/`.
  - `ureq = { version = "3.5.0", features = ["json"] }` (L37) enables `json`, yet `icon_library.rs` reads string bodies and calls `serde_json::from_str` manually.
- `src-tauri/shell-ext/Cargo.toml`:
  - Uses `edition = "2021"` while `src-tauri/Cargo.toml` uses `edition = "2024"`.
  - Lists unused feature flags `Win32_Security`, `Win32_System_Environment`, `Win32_System_SystemServices`.
- `package.json` vs `package-lock.json`: Root `package.json` is `"0.2.5"` without a `"license"` field, while `package-lock.json` root entry still says `"0.1.0"`.

---

## 7. Review of Issues, Release History, and Closed PR #1

### 7.1 GitHub Issues & Release History
- **Issues:** `gh issue list --state all` returned `[]` (no open or closed GitHub issues).
- **Releases (`v0.1.0` to `v0.2.5`):**
  - `v0.1.0` (2026-10-28): Initial Tauri 2 + Win32 shell integration, color presets, recursive trees, cache repair, undo/redo.
  - `v0.2.0` - `v0.2.2` (2026-10-30): Icon Designer (flap masking, stickers), selective undo, auto-updater, NSIS 24-bit BMP images, flap cropping adjustments.
  - `v0.2.3` - `v0.2.4` (2026-11-03 to 2026-11-25): Bundled authentic Windows 11 folder assets extracted from FolderIco, unified Color & HSL tab, 1,870+ online sticker integration, preview blob cache sync.
  - `v0.2.5` (2026-12-08, `e49ebbb`): Headless Explorer CLI, single-instance `--folder` handoff, `UndoManager` mtime disk sync, HKCU cascading menu, Rust `IExplorerCommand` COM DLL (`shell-ext`) + Sparse MSIX packaging, `SHGetSetFolderCustomSettings` + `IShellWindows` refresh, NSIS hooks.

### 7.2 Evaluation of Closed PR #1 (`ElectroJam-Lab`, closed 2026-12-01, unmerged)
PR #1 (`"feat: improve Windows icon workflows and localize the design studio"`, 12,588 diff lines across 65 files) targeted pre-`v0.2.5` code and was rightly not merged blindly because it mixed large UI/localization rewrites with unrequested scope (e.g., Simplified Chinese i18n, SF Symbols local pack loader, removing Color & HSL tab). However, it contains several **high-value engineering fixes** worth selectively adopting:

**Useful Changes to Adopt (Adapted for `v0.2.5` Architecture):**
1. **Tauri 2 Native Drag-and-Drop (`App.tsx`, `CustomIconTab.tsx`):** Replaced broken `File.path` with `getCurrentWebview().onDragDropEvent(...)`, `devicePixelRatio` coordinate conversion, `document.elementFromPoint` hit-testing, and single-item drop validation.
2. **Robust `desktop.ini` Encoding & Atomic Replacement (`src-tauri/src/shell/desktop_ini.rs`):**
   - Full UTF-16 LE/BE BOM, UTF-8 BOM, and Windows `CP_ACP` (`MultiByteToWideChar`) decoding; writes UTF-16 LE BOM atomically via `tempfile` + `ReplaceFileW`.
   - Case-insensitive INI key matching (`IconResource`, `IconFile`, `IconIndex`), `rsplit_once(',')` for comma-containing paths, and quote trimming.
   - `retry_sharing` backoff (`30, 70, 140, 280, 450 ms`) on Windows sharing/lock errors (`5, 32, 33`) and preservation of existing `FILE_ATTRIBUTE_READONLY` on `desktop.ini`.
3. **Preserve Folder Attributes & Targeted Shell Refresh (`attributes.rs`, `folder_icon.rs`, `notify.rs`):**
   - Only clearing folder attributes when `desktop.ini` is actually deleted; avoiding attribute rollback leaks when `write_icon_resource` fails; refreshing Desktop view via `IShellWindows::FindWindowSW(CSIDL_DESKTOP)` (`SWC_DESKTOP`) and verifying applied icon via `SHGetFileInfoW(SHGFI_ICONLOCATION)`.
4. **Async Tauri Commands (`#[tauri::command(async)]` / `run_blocking`):** Unblocks the WebView2 UI thread during network requests, image encoding, and recursive folder mutations.
5. **Security & Input Guardrails (`icon_library.rs`, `icon_designer.rs`):** Host-prefix restriction (`https://static.folderico.com/...`) and explicit 4 MiB response size cap (`with_config().limit(...)`) on remote sticker downloads, plus PNG dimension validation in `save_designed_icon`.
6. **Single-Instance Queue + Startup Focus Protection (`App.tsx`, `useFolderIcon.ts`):** Request-version counters (`selectionVersion`, `folderVersion`, `folderSelectionVersion`) preventing stale async preview overwrites, plus `take_folder_launch` queued behind `listen` to eliminate startup race conditions.
7. **Hidden Window Startup (`tauri.conf.json` `"visible": false` + `.show()` after mount):** Eliminates initial white flash on launch (provided `core:window:allow-show` is granted).

**Changes from PR #1 to Reject / Defer:**
- Do **not** merge PR #1's `Start-Dev.cmd` hardcoded paths, Simplified Chinese UI rewrite, removal of `ColorWheel` / `IconGrid` tab, or `scripts/build_sf_symbols.py` (Apple SF Symbols assets carry restrictive Apple licensing!).
- Do **not** merge PR #1's removal of `v0.2.5`'s `context_menu.rs` / `shell-ext` in favor of PR #1's simpler `folder_menu.rs` ("Open in FolderPainter" only): retain `v0.2.5`'s full preset + restore cascading menus while borrowing PR #1's WiX custom-action/registry ideas as needed.

---

## 8. Dependency and Asset Licensing Inventory

### 8.1 Rust Dependencies (`cargo metadata --filter-platform x86_64-pc-windows-msvc`)
- **Main Crate (`src-tauri/Cargo.toml`):** 13 direct dependencies (`dirs 6`, `image 0.25`, `serde 1`, `serde_json 1`, `tauri 2`, `tauri-build 2`, `tauri-plugin-dialog 2`, `tauri-plugin-opener 2`, `tauri-plugin-process 2`, `tauri-plugin-single-instance 2`, `tauri-plugin-updater 2`, `ureq 3.5.0`, `windows 0.60`); **318 external crates** resolved on `x86_64-pc-windows-msvc` (**524** across all platforms in `Cargo.lock`).
  - Permissive (MIT / Apache-2.0 / BSD-3-Clause / ISC / Zlib / CC0 / Unicode-3.0 / CDLA-Permissive-2.0): **313** crates on Windows.
  - Weak-copyleft (MPL-2.0): **5** transitive crates via `tauri-utils` / `dirs` (`cssparser 0.37.0`, `cssparser-macros 0.7.1`, `dtoa-short 0.3.5`, `option-ext 0.2.0`, `selectors 0.38.0`). Compatible with MIT binaries provided unmodified MPL-2.0 crate source notice obligations are met (standard for Tauri apps).
  - Unmodified cross-platform lockfile also contains `r-efi` (`MIT OR Apache-2.0 OR LGPL-2.1-or-later`, not resolved on Windows).
- **Shell Extension Crate (`src-tauri/shell-ext/Cargo.toml`):** 4 direct dependencies (`serde`, `serde_json`, `windows 0.60`, `windows-core 0.60`); **22 external crates**, 100% permissive (`MIT OR Apache-2.0`, `Unlicense OR MIT`, `MIT`, `(MIT OR Apache-2.0) AND Unicode-3.0`).

### 8.2 Frontend Dependencies (`package.json` / `package-lock.json`)
- **Runtime (7):** `@tauri-apps/api`, `@tauri-apps/plugin-dialog`, `@tauri-apps/plugin-opener`, `@tauri-apps/plugin-process`, `@tauri-apps/plugin-updater`, `react` (`^19.1.0`), `react-dom` (`^19.1.0`).
- **Dev (9):** `@tailwindcss/vite`, `@tauri-apps/cli`, `@types/react`, `@types/react-dom`, `@vitejs/plugin-react`, `lucide-react` (bundled if imported; listed in `devDependencies` though used at runtime), `tailwindcss`, `typescript` (`~6.0.3`), `vite` (`^8.0.16`).
- **License Summary across `package-lock.json`:** 57 MIT, 13 `Apache-2.0 OR MIT`, 4 `MIT OR Apache-2.0`, 2 `Apache-2.0`, 3 `ISC`, 1 `BSD-3-Clause`, 24 `MPL-2.0` (`lightningcss*` dev build tool), and 1 root entry (`folderpainter`) missing a `"license"` field in `package.json`.

### 8.3 Proprietary Assets & Third-Party Content Risk (CRITICAL)
| Asset / Source | Location | Provenance & License Status | Risk |
|---|---|---|---|
| 13 preset `.ico` files (`azure.ico` .. `yellow.ico`) | `src-tauri/assets/windows11_folders/*.ico` | **Proprietary.** SHA-256 identical to `FolderIco\install\Windows11\favorite-icons\fld_*.ico`; commented `"extracted from FolderIco"`. | **High IP/Copyright Violation** if distributed under MIT |
| 14 folder `.png` files (`windows_default_folder.png` + `windows11_folders/*.png`) | `src/assets/` and `src-tauri/assets/` (duplicated) | Extracted/derived from Windows 11 / FolderIco folder artwork; no MIT license grant from Microsoft or FolderIco. | **High IP/Trademark Risk** |
| Online Icon & Sticker Catalog (`api.folderico.com`, `static.folderico.com`) | `src-tauri/src/commands/icon_library.rs`, `CachedIconImage.tsx` | Unofficial scraping/use of proprietary `FolderIco` API endpoints; third-party icon packs (author attribution shown, license terms unknown/unverified). | **High Availability & Legal Risk** |
| Application Logo & Installer Art (`logo.png`, `icon.ico`, `nsi/*.bmp`) | `src/assets/logo.png`, `docs/logo.png`, `src-tauri/icons/` | Project branding assets; clean if original, though `nsis_assets.rs:158` references external local file `Folder Paintbrush Icon.png`. | Low |
| `brag-output/` (local only, gitignored) | `brag-output/composition/assets/` | Contains 75+ third-party brand/app PNGs and `.mp3`/`.ogg` audio; **gitignored**, not shipped, keep excluded. | Low (local only) |

---

## 9. Current Build and Test Status

All checks were executed directly against commit `e49ebbb57e42f7df0565375907520f0e5c264c8c` on Windows (`rustc 1.97.1`, `cargo 1.97.1`, `node v26.13.1`, `npm 11.20.0`, `tsc 6.0.3`, `vite 8.3.5`).

| Check | Command | Outcome | Details / Caveats |
|---|---|---|---|
| Frontend Typecheck + Build | `npm run build` (`tsc && vite build`) | **PASS** (exit 0, `3.31s`) | Zero TS/Vite errors; bundles 990 KB `logo.png` and duplicate folder PNGs into `dist/`. |
| Local Typecheck | `.\node_modules\.bin\tsc.cmd --noEmit` | **PASS** (exit 0) | Clean under `strict: true`, `noUnusedLocals`, `noUnusedParameters`. |
| Main Rust Unit Tests | `cargo test --manifest-path src-tauri/Cargo.toml` | **PASS** (42 passed, 0 failed, `2.58s`) | **Caveat:** 2 tests hit live `api.folderico.com`; 5 tests read/write/mutate real `%LOCALAPPDATA%` (`icon_repair` deletes Explorer icon caches!). |
| Shell-Ext Unit Tests | `cargo test --manifest-path src-tauri/shell-ext/Cargo.toml` | **PASS** (6 passed, 0 failed, `0.01s`) | **Warning:** 2 MSVC `LNK4104` warnings (`DllCanUnloadNow`, `DllGetClassObject` should be `PRIVATE`). |
| Clippy (Main Crate) | `cargo clippy --manifest-path src-tauri/Cargo.toml -- -W clippy::all` | **PASS with 66 warnings** | 28 collapsible `if`, 28 manual range checks, 4 redundant closures, 2 redundant casts, 1 `div_ceil`, 1 duplicate `Vec::push` check, 1 `?` refactor, 1 `io::Error::other`. |
| Clippy (`shell-ext`) | `cargo clippy --manifest-path src-tauri/shell-ext/Cargo.toml -- -W clippy::all` | **PASS with 8 warnings** | `arc_with_non_send_sync` (`Arc<Vec<IExplorerCommand>>` L492), 5 `not_unsafe_ptr_arg_deref`, `new_without_default`, `missing_safety_doc`. |
| `FolderPainterShell.msix` Signature | `Get-AuthenticodeSignature src-tauri\resources\context_menu_bundle\FolderPainterShell.msix` | **NotSigned** | Confirming non-DevMode UAC cert-trust flow cannot succeed on staged build. |
| Release Installer Build (`npm run tauri build`) | Not re-run during read-only audit | Not run | Last release artifacts (`v0.2.5`) exist in `src-tauri/target/release/` and GitHub Release `v0.2.5`. |

---

## 10. Migration Requirements

When implementing the fixes identified in this audit, existing `v0.2.x` user installations require explicit backward-compatible migration:

1. **`history.json` Schema Evolution (`UndoEntry`):**
   - Existing `history.json` files (e.g., observed `v0.2.5` file of 503 KB) contain `UndoEntry` objects without per-child snapshot arrays (`children: Vec<FolderSnapshot>`) and with large inline `preview_data_url` strings.
   - **Migration:** Add `#[serde(default)]` fields (`children`, `schema_version`, `failed_count`), treat legacy `recursive: true` entries with empty `children` carefully (prompt or fall back explicitly rather than silently fabricating child states), and strip/externalize `preview_data_url` thumbnails into a thumbnail cache or derive previews from `new_icon` `.ico` path on demand to reduce `history.json` from ~2 MB to <20 KB.
2. **Separating `$INSTDIR` (`%LOCALAPPDATA%\FolderPainter`) from User Data (`%LOCALAPPDATA%\com.folderpainter.app` or `%APPDATA%\FolderPainter`):**
   - Moving runtime storage out of `$INSTDIR` is critical so installer/uninstaller upgrades never collide with user icons and history.
   - **Migration:** On first launch after upgrade, detect legacy `%LOCALAPPDATA%\FolderPainter\{history.json, settings.json, icons, custom_icons, library_icons, cache, context_menu}`. **Important:** Do **not** blindly move `icons\`, `custom_icons\`, or `library_icons\` if existing folders on the user's disk have `desktop.ini` `IconResource=` pointing to `%LOCALAPPDATA%\FolderPainter\icons\...`! Instead:
     - Either rewrite known `desktop.ini` paths recorded in `history.json` + keep a compatibility read/symlink or keep applied `.ico` files in a stable user-owned location (`%LOCALAPPDATA%\FolderPainterData\` or `%USERPROFILE%\.folderpainter\`) with explicit migration that updates `desktop.ini` entries referenced in `history.json` before moving files, OR keep `icons/`/`custom_icons/`/`library_icons/` undisturbed during v0.3 migration while moving `history.json`, `settings.json`, `cache/`, and `context_menu/` cleanly and only writing *new* `.ico` files to the separated data root.
3. **`desktop.ini` Encoding Upgrade:**
   - Existing folders customized by FolderPainter `v0.1.0 - v0.2.5` have UTF-8 `desktop.ini` files (when fallback path ran) or UTF-16 LE BOM files (when `SHGetSetFolderCustomSettings` succeeded). Any new parser must seamlessly read UTF-16 LE/BE BOM, UTF-8 BOM, UTF-8, and Windows `CP_ACP`, and normalize writes to UTF-16 LE BOM (`0xFF 0xFE`) with `\r\n`.
4. **Sparse MSIX Re-Registration (`AppxManifest.xml`):**
   - Fixing `MinVersion` in `build-context-menu.ps1` and changing `pkg/<version>` requires `apply_startup_context_menu_sync` to detect a manifest hash/version change (not only missing `SHELL_EXT_DLL_NAME`!) so users upgrading from `v0.2.5` automatically re-register the corrected `AppxManifest.xml`.
5. **Context Menu Mode Preservation:**
   - Preserve existing `settings.json` (`classic_opt_out`, `preferred_mode`). Do not overwrite `preferred_mode = "win11_modern"` to `"classic"` on transient upgrade errors.

---

## 11. Ordered Implementation Roadmap

### Phase 1: Packaging, Security, and Critical Correctness (No Breaking API Changes)
1. **Fix `build-context-menu.ps1` & Shell-Ext Linkage:**
   - Fix `[regex]::Replace` in `src-tauri/scripts/build-context-menu.ps1` (replace `<Identity ... Version="..."` explicitly using `[regex]::new(...).Replace($raw, $replacement, 1)` or XML DOM editing) so `<TargetDeviceFamily MinVersion="10.0.19041.0">` is never corrupted.
   - Add a `.def` file to `src-tauri/shell-ext` marking `DllGetClassObject` and `DllCanUnloadNow` `PRIVATE` (resolving `LNK4104`), replace `transmute(puicommand)` with safe pointer slice indexing, and update `shell-ext` to Rust edition `2024`.
   - Resolve `FolderPainterShell.msix` signing strategy: either configure a release self-signed or CA cert in CI so `Trust Signed Package Certificate (UAC)` works, or accurately gate the non-DevMode UI option when `FolderPainterShell.msix` is unsigned.
2. **Harden `desktop.ini`, Attributes, and Reparse-Point Safety:**
   - Adopt PR #1's UTF-16 LE/BE + `CP_ACP` + atomic `tempfile` + `ReplaceFileW` + `retry_sharing` INI implementation in `src-tauri/src/shell/desktop_ini.rs`.
   - Fix `read_icon_resource` / `get_folder_current_icon_preview` to use `rsplit_once(',')`, strip quotes, expand `%ENV%` paths, and extract `.dll`/`.exe` icon resources (via Win32 `ExtractIconExW` / `SHGetFileInfoW`) or gracefully display fallback without failing undo.
   - Only call `clear_folder_system` when `desktop.ini` is actually deleted (or no longer contains `[.ShellClassInfo]` / `[ViewState]`).
   - Add `FILE_ATTRIBUTE_REPARSE_POINT` check (`symlink_metadata`) on root and child entries, depth/count limits, and drive-root/OS-directory protection (`C:\`, `C:\Windows`, etc.) in `folder_icon.rs`.
3. **Security Hardening (CSP & URL/Image Validation):**
   - Configure a strict Tauri CSP in `tauri.conf.json` (allowing `'self'`, `data:`, `blob:`, and explicit `https://static.folderico.com` if online catalog remains).
   - Validate all remote URLs in `download_and_convert_icon` and `generate_designed_icon` (`https://` scheme + explicit domain allowlist + 4 MiB byte cap + image dimension cap prior to RGBA8 decode).

### Phase 2: Undo/Redo Integrity, Concurrency, and Error Propagation
4. **Per-Folder Recursive Snapshots & Partial-Failure Recording:**
   - Extend `UndoEntry` with `children: Vec<FolderSnapshot>` (`path`, `previous_icon`, `previous_attrs`), pre-capturing every traversed directory's previous state before mutation.
   - Return structured batch results (`succeeded`, `failed: Vec<{ path, error }>`) from recursive operations and record an undo entry whenever `succeeded > 0`, even on partial failures.
5. **Fix Silent Errors & Cross-Process History Locking:**
   - Perform filesystem restoration **before** committing stack changes in `undo_last`, `redo_last`, and `undo_specific`; propagate errors cleanly to the UI and set non-zero process exit codes on CLI errors (`cli.rs`, `lib.rs`).
   - Replace timestamp-modulo IDs with monotonic UUID/counter IDs (`uuid` or timestamp+atomic+pid).
   - Guard `history.json` read-modify-write across GUI and CLI processes using a Win32 named mutex (`CreateMutexW`) or OS file lock (`LockFileEx`), and remove inline base64 PNGs from `history.json` (derive thumbnails on demand or store small files in cache).
   - Add a filesystem watcher (`notify` or lightweight timer/event) or IPC signal so visible unfocused GUI windows reflect headless CLI changes immediately.

### Phase 3: Frontend Reliability, WYSIWYG Parity, and Test Isolation
6. **Fix Drag-and-Drop, Async IPC, and UI Error Reporting:**
   - Replace `File.path` drops with `getCurrentWebview().onDragDropEvent(...)` in `App.tsx` and `CustomIconTab.tsx`, validating directory vs image file types.
   - Convert heavy Tauri commands (`fetch_*`, `download_and_convert_icon`, `convert_image_to_icon`, `generate_*`, `apply_icon_tracked`, `restore_icon_tracked`, `repair_icon_cache`) to `async` (`#[tauri::command(async)]` / `spawn_blocking`).
   - Surface user-visible errors in `CustomIconTab`, `IconDesignerTab`, `IconGrid`, `ColorWheel`, and `IconLibraryTab`; fix single-instance launch folder race (`takeLaunchFolder` + event queue).
7. **Unify Designer Geometry, Presets, and `.ico` Direct Import:**
   - Eliminate frontend/backend geometry mismatch in `IconDesignerTab` vs `icon_designer.rs` (`224` vs `256`, center `136` vs `154`) and share a single source of truth for preset definitions (eliminating duplicated asset/preset tables and 14 duplicate PNGs).
   - Expose `.ico` explicitly in `CustomIconTab.tsx` and support lossless passthrough/copy of valid multi-res `.ico` files.
   - Fix `IconLibraryTab` collection filtering (`collectionId`) and offline Unicode emoji keyword search (`emojibase-data` or lightweight keyword table).
8. **Remove Dead Code & Isolate Automated Tests:**
   - Delete dead files (`ActionBar.tsx`, `FolderPicker.tsx`, `Sidebar.tsx`, `App.css`, `react.svg`, unused commands `apply_icon`/`restore_icon`, move `nsis_assets.rs` to an `examples/`/`xtask` binary).
   - Refactor all unit tests to inject temporary base directories (never touching real `%LOCALAPPDATA%`), mark live-API tests `#[ignore]` or replace with mock HTTP fixtures, and add integration tests for recursive partial failure, UTF-16 `desktop.ini`, and comma paths.

### Phase 4: Asset Licensing Resolution, Data/Install Separation, and Installer Parity
9. **Resolve Asset Licensing & Offline Catalog:**
   - Replace all 13 `FolderIco`-extracted `.ico` and `.png` files with clean-room, open-licensed (MIT/CC0/Apache-2.0) or procedurally generated Windows-11-style folder assets (generated from an original MIT-licensed SVG/vector template at build time or runtime), eliminating all proprietary binary assets.
   - Either replace `api.folderico.com` with an open-licensed icon/emoji repository (e.g., Fluent UI System Icons / Twemoji / OpenMoji / Tabler / Lucide with proper attribution) or make online third-party catalog clearly optional, attributed, and non-blocking, and update `README.md` honestly.
10. **Separate AppData from `$INSTDIR` and Add WiX Lifecycle Hooks:**
    - Relocate runtime state (`history.json`, `settings.json`, `cache/`, `context_menu/`, and new icon caches) to `%LOCALAPPDATA%\com.folderpainter.app\` (with safe migration for existing `%LOCALAPPDATA%\FolderPainter\` icons referenced by `desktop.ini`).
    - Add WiX custom actions (`wix/*.wxs`) for `--context-register-classic` and `--uninstall-cleanup` parity with NSIS, and replace startup `powershell.exe` spawning with direct WinRT/registry queries.

---

## 12. Existing Features That Must Not Regress

1. **Instant Windows Explorer Icon Refresh:** Immediate visual updates on target folders, parent folder views, and the Desktop via `SHGetSetFolderCustomSettings`, `SHCNF_FLUSH` PIDL `SHChangeNotify`, and `IShellWindows` refresh (`notify.rs`, `desktop_ini.rs`).
2. **Existing `desktop.ini` Metadata Preservation:** Retaining `[ViewState]`, `LocalizedResourceName`, and non-icon sections when applying or restoring icons.
3. **Zero Resident Background Processes:** App exits immediately after headless CLI operations (`<50ms` target) with no tray icon or daemon service.
4. **Explorer Right-Click Context Menu (`Directory` and `Directory\Background`):**
   - Classic per-user `HKCU` cascading menu with preset `.ico` thumbnails, separator, Restore Default Icon, and More Icons (Open FolderPainter).
   - Windows 11 native top-level `IExplorerCommand` COM menu via Sparse MSIX (`pkg\<version>`) with automatic suppression of Classic entries to avoid duplicates.
   - Persisted `classic_opt_out` and `preferred_mode` across upgrades, and clean removal on uninstall.
5. **Single-Instance Handoff:** Clicking `"More Icons (Open FolderPainter)..."` focuses an existing window and selects the requested folder without spawning duplicate GUI windows.
6. **Core Icon Customization Workflows:**
   - Color Presets + custom HSL Color Engine + authentic default folder preview/restore.
   - Custom Icon Designer (flap-masked cover upload with cover/contain/custom pan & resize, vector badges with tinting, emojis/stickers, opacity/scale/presets).
   - Local image-to-multi-resolution-ICO (`256, 48, 32, 16`) conversion.
   - Selective visual Undo (revert a specific history entry out-of-order) and Redo.
7. **Theme & Auto-Updater:** Native Windows DWM light/dark titlebar synchronization (`set_window_theme`) and Minisign-verified `tauri-plugin-updater` updates (`latest.json`).
