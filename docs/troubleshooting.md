# FolderPainter Troubleshooting Guide

## 1. Custom Folder Icon Does Not Appear Immediately in Explorer

Windows Explorer caches folder thumbnails and reads `desktop.ini` only when directory metadata hints are present.

- **Click `Repair Icons`** in the top toolbar (runs `repair_icon_cache`, clears local icon cache triggers, broadcasts `SHCNE_ASSOCCHANGED`, and refreshes open Explorer windows).
- Verify folder attributes: Windows requires folders with `desktop.ini` customizations to retain `FILE_ATTRIBUTE_SYSTEM` (or `READONLY`), while `desktop.ini` itself requires `HIDDEN | SYSTEM`. FolderPainter sets these automatically and restores prior attributes on Undo.
- If a folder lives inside a cloud sync directory (OneDrive / Dropbox / iCloud Drive), cloud clients can delay or override `desktop.ini` syncing across machines. Enable **Portable (`.folderpainter.ico`)** in the sidebar to store the icon beside `desktop.ini` using a relative `IconResource=.folderpainter.ico,0` path.

## 2. Windows 11 Context Menu Shows Classic Entry Only (Or Fails to Enable Modern Mode)

Windows 11 top-level Explorer menus require a packaged identity (`Sparse MSIX` package `FolderPainterContextMenu` backed by `folderpainter_shell_ext.dll`).

- **Unsigned builds require Developer Mode:** On Windows 11, sideloading an unsigned Sparse MSIX package requires **Settings -> System -> For developers -> Developer Mode** to be turned On, unless the MSIX is signed with a locally trusted certificate.
- If Sparse MSIX registration is unavailable, open **Context Menu** in FolderPainter and select **Classic Mode** (appears reliably under *Show more options* or directly on Windows 10, with no Developer Mode requirement).
- If you previously relocated or unpacked a portable build to another folder, opening **Context Menu** highlights executable path mismatches so you can re-sync with one click.

## 3. Windows SmartScreen Displays "Windows protected your PC"

If launching an un-notarized GitHub release build:

1. Do **not** turn off Windows SmartScreen globally.
2. Verify the downloaded file SHA-256 hash against the GitHub Release page checksums.
3. Click **More info** and review the file name/source before choosing **Run anyway**, or build from source (`npm install && npm run tauri build`).

## 4. WebView2 Runtime Missing on Windows 10

If launching FolderPainter on an older offline Windows 10 workstation fails due to missing WebView2:

1. Download Microsoft's official **WebView2 Evergreen Standalone Installer** (`x64`) from Microsoft on a connected PC.
2. Run it on the target machine, then relaunch FolderPainter.

## 5. Update Check or Download Fails

- **Offline / Firewall / GitHub Rate Limit:** FolderPainter remains 100% usable offline for My Library, Color & HSL presets, Icon Designer, context-menu pinning, and `.folderpack` imports/exports. You can turn off startup checks in **Settings -> Update Preferences**.
- **Signature Verification Error:** If `tauri-plugin-updater` rejects a manifest or package signature, do not manually install unverified executables from mirrors; download only from `https://github.com/sizwinz/FolderPainter/releases` or wait for a properly signed release artifact.
- **File Lock During Update Install:** Close any open FolderPainter windows or stuck background processes (`folderpainter.exe`), then click **Retry**.

## 6. "History or External Conflict Detected" or "Interrupted Operation" Prompt

- **Interrupted Operation Banner:** Appears on startup if Windows shut down or FolderPainter terminated mid-way through a multi-directory apply/restore. Choose **Rollback** (restores pre-operation snapshots from the SQLite journal cleanly), **Keep Applied**, or **Dismiss**.
- **Conflict Prompt on Selective Undo:** Appears when another action touched the same folder more recently or `desktop.ini` was edited outside FolderPainter. Review the listed folder path(s) and choose **Cancel** (safe default) or **Overwrite Anyway** if you intend to restore that snapshot.
- **Legacy Recursive History:** Undo entries migrated from pre-v0.2.6 `history.json` stored only root folder metadata; FolderPainter flags them rather than blindly writing root icons across children.

## 7. Imported Icons Show Errors or Zero Files Discovered

- FolderPainter validates file contents by magic bytes rather than trusting filename extensions. Plain images renamed to `.ico` or corrupted headers are skipped with per-file diagnostics while valid siblings import cleanly.
- Symbolic links, NTFS junctions, and protected OS directories (`Windows`, `Program Files`, root drives, recycle bins) are deliberately skipped to prevent infinite loops and system breakage.
