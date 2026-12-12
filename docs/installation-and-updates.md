# FolderPainter Installation, Upgrade, and Updater Guide

This guide covers supported Windows versions, installer behavior (NSIS and MSI), WebView2 prerequisites, Windows SmartScreen guidance, and automatic update verification.

## 1. Supported Windows Versions

- **Windows 10 (64-bit, Build 19041 / Version 2004 or newer):** Classic cascading Explorer context menu (`HKCU`), desktop application, CLI (`folderpainter-cli.exe`), portable `.folderpainter.ico` folders, and `.folderpack` workflows.
- **Windows 11 (64-bit):** All Windows 10 capabilities plus native top-level `IExplorerCommand` Explorer integration (registered via Sparse MSIX package `FolderPainterContextMenu` when Windows Developer Mode or a trusted code-signing certificate is active).
- **Windows 7 / 8 / 8.1:** Not supported (Tauri 2 WebView2 and Windows 10+ APIs require Windows 10 Build 19041 or later).

## 2. WebView2 Runtime Prerequisite

FolderPainter uses Microsoft Edge WebView2 on Windows instead of bundling a full Chromium binary.

- `src-tauri/tauri.conf.json` configures `"webviewInstallMode": { "type": "downloadBootstrapper", "silent": true }`.
- On Windows 11, Evergreen WebView2 is preinstalled by the OS.
- On older Windows 10 machines lacking WebView2, the NSIS / MSI installer invokes Microsoft's official WebView2 Evergreen Bootstrapper silently if online, or you can install Microsoft's standalone **Evergreen WebView2 Runtime** manually when provisioning offline systems.

## 3. NSIS Setup (`.exe`) vs Windows Installer (`.msi`)

FolderPainter configures both Windows packaging targets in `src-tauri/tauri.conf.json`:

| Feature | NSIS Installer (`*-setup.exe`) | WiX MSI (`*.msi`) |
|---|---|---|
| Scope | Per-user (`installMode: "currentUser"`, no admin UAC required for default install) | Standard MSI package with pinned upgrade identity (`upgradeCode: dfb90a72-8879-5cf7-9972-9b28e88c46ca`) |
| Installer Languages | English and Simplified Chinese (`displayLanguageSelector: false`, auto-detected by OS locale) | English (`en-US`) and Simplified Chinese (`zh-CN`) |
| Downgrade Guard | Enabled (`allowDowngrades: false`) | Enabled (`allowDowngrades: false`) to protect SQLite schema migrations (`user_version = 4`) |
| Install Context Menu Hook | Runs `folderpainter.exe --context-register-classic` in `NSIS_HOOK_POSTINSTALL` (`src-tauri/windows/hooks.nsh`), preserving user opt-outs | Context menu activates cleanly on first application launch via `apply_startup_context_menu_sync` (respecting user opt-outs) |
| Uninstall Cleanup Hook | Runs `folderpainter.exe --uninstall-cleanup` during uninstall (`$UpdateMode <> 1`), removing `HKCU` menu entries, staged `context_menu/` files, and Sparse MSIX registration while preserving `%LOCALAPPDATA%\com.folderpainter.app\folderpainter.db` and `library_assets\` | Removes application binaries while preserving user SQLite history and custom icon assets; run `folderpainter.exe --uninstall-cleanup` prior to manual cleanup if removing Explorer menu keys completely |

### Upgrade & Relocated Executable Handling

- Upgrading over an existing NSIS or MSI installation keeps `%LOCALAPPDATA%\com.folderpainter.app\` untouched (`folderpainter.db`, `library_assets\`, `context_menu_settings.json`).
- SQLite runs transactional forward schema migrations (`v1 -> v2 -> v3 -> v4`) automatically when opening existing databases.
- If the installation directory changes, `apply_startup_context_menu_sync` detects the updated executable path and refreshes Classic `HKCU` commands, `menu.json`, and Sparse MSIX registration without overriding intentional user settings.

## 4. Windows SmartScreen & Code Signing

FolderPainter uses **two separate signing mechanisms** with distinct security roles:

1. **Windows Executable / Installer Authenticode Signing (OS Trust & SmartScreen):**
   - Unsigned open-source binaries downloaded from the internet may trigger a Windows Defender SmartScreen notice (`Windows protected your PC`) until an Authenticode OV/EV certificate or SmartScreen reputation accrues.
   - **Never disable Windows Defender SmartScreen or Windows security features system-wide.**
   - To verify an unsigned release manually: confirm the installer's SHA-256 checksum matches the official release checksum, click **More info -> Run anyway** only after verification, or compile locally from source via `npm run tauri build`.
   - For maintainers building Sparse MSIX packages with enterprise/developer signing, pass `FOLDERPAINTER_MSIX_PFX` and `FOLDERPAINTER_MSIX_PFX_PASSWORD` to `src-tauri/scripts/build-context-menu.ps1` (private keys must never be committed to git).

2. **In-App Updater Verification (Ed25519 / Minisign):**
   - `tauri-plugin-updater` verifies update manifests (`https://github.com/sizwinz/FolderPainter/releases/latest/download/latest.json`) and binary payloads using the embedded Minisign public key in `src-tauri/tauri.conf.json`.
   - Minisign verification protects update integrity independently of Windows Authenticode certificates. Private signing keys remain strictly outside the repository (`TAURI_SIGNING_PRIVATE_KEY` in release secrets only).

## 5. Update Preferences & Failed-Update Recovery

- Configure automatic startup update checks in **Settings -> Update Preferences** (`Automatically check for updates on launch`).
- Disable startup checks completely for air-gapped or strictly offline deployments. Manual checks remain available in the header (`Updates`) and Settings (`Check for Updates Now`).
- If an update download or signature verification fails, the status banner keeps the actionable error visible with **Retry** and **Dismiss** controls without modifying your existing installation or library database.
