# FolderPainter Cross-Platform Feasibility Study (Phase 6)

This architectural feasibility study evaluates whether FolderPainter can expand from Windows 10/11 to Linux desktop environments and macOS without degrading Windows reliability or creating unsustainable maintenance overhead.

> [!IMPORTANT]
> Cross-platform viability is evaluated on actual folder customization, metadata preservation, exact restoration, visual refresh, and file-manager integration - not merely whether React 19 and the Tauri WebView shell compile on another operating system.

---

## 1. Existing Platform Coupling Audit

### 1.1 Build Toolchain, Dependencies, and Bundling

| Area | File & Reference | Current Windows Coupling | Impact on Non-Windows Builds |
|---|---|---|---|
| Crate dependency | `src-tauri/Cargo.toml:37-55` | `windows = "0.60"` (18 Win32 feature groups) sits in `[dependencies]` instead of `[target.'cfg(windows)'.dependencies]` | Fails or attempts to resolve Windows-only bindings unconditionally on Linux/macOS targets |
| Package description | `src-tauri/Cargo.toml:4` | `description = "Custom Folder Icons for Windows"` | Metadata/packaging branding only |
| Pre-build hooks | `package.json:9`, `src-tauri/tauri.conf.json:7-9` | `beforeDevCommand` and `beforeBuildCommand` run `npm run build:context-menu` -> `powershell -NoProfile -ExecutionPolicy Bypass -File src-tauri/scripts/build-context-menu.ps1` | Fails immediately on macOS/Linux hosts lacking Windows SDK `makeappx.exe` and COM DLL targets |
| Resource bundle | `src-tauri/tauri.conf.json:40-42` | `"resources": { "resources/": "" }` stages `folderpainter_shell_ext.dll`, `AppxManifest.xml`, and `FolderPainterShell.msix` | Requires splitting platform bundle overrides (`tauri.windows.conf.json`, etc.) |
| Window subsystem | `src-tauri/src/main.rs:2` | `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` | Safe no-op on non-Windows targets |
| Capabilities | `src-tauri/capabilities/default.json`, `desktop.json` | `desktop.json` already lists `["macOS", "windows", "linux"]`; `default.json` has no OS restriction | Already portable |
| Bundle icons | `src-tauri/tauri.conf.json:33-39` | Already includes `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`, `icon.ico` | Ready for multi-OS installers |
| Single instance & updater | `src-tauri/Cargo.toml:66-68` | `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]` | Ready cleanly across Windows, macOS, and Linux |

### 1.2 Backend Code Coupling

1. **Win32 Filesystem, Attributes, and `desktop.ini` (`src-tauri/src/shell/`):**
   - `desktop_ini.rs`: Uses `[.ShellClassInfo]` (`IconResource=...,<index>` and legacy `IconFile=`/`IconIndex=`), `ExpandEnvironmentStringsW`, legacy `CP_ACP` decoding via `MultiByteToWideChar`, atomic `ReplaceFileW`, and `SetFileAttributesW` (`FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM`).
   - `attributes.rs`: Uses `GetFileAttributesW`, `SetFileAttributesW`, `FILE_ATTRIBUTE_SYSTEM | READONLY`, sharing-violation retry codes (`5`, `32`, `33`), and `FILE_ATTRIBUTE_REPARSE_POINT` junction checks.
   - `notify.rs` and `commands/icon_repair.rs`: Uses `SHChangeNotify` (`SHCNE_UPDATEITEM`, `SHCNE_UPDATEDIR`, `SHCNE_ASSOCCHANGED`), `SHILCreateFromPath`, `SHGetFileInfoW`, `SetFileTime` (`CreateFileW` with `FILE_FLAG_BACKUP_SEMANTICS`), STA COM automation (`IShellWindows`, `IShellBrowser`, `IShellView::Refresh`), and `%LOCALAPPDATA%\Microsoft\Windows\Explorer\iconcache*` deletion.
2. **PE Binary Icon Extraction (`src-tauri/src/commands/folder_icon.rs:104-216`):**
   - `extract_binary_icon_rgba` calls `ExtractIconExW`, `GetIconInfo`, and `GetDIBits` for `.dll`, `.exe`, `.icl`, and `.mun` references; has a `#[cfg(not(windows))]` stub returning `None`.
3. **Path Canonicalization and Safety Guards:**
   - `canonical_folder_key` (`src-tauri/src/storage/db.rs:11-28`) strips `\\?\` / `\\?\UNC\`, rewrites `/` to `\`, and lowercases all paths (`normalized.to_lowercase()`). On **case-sensitive Linux filesystems** (ext4, Btrfs, XFS), lowercasing collapses distinct directories (`/work/App` vs `/work/app`), causing false conflict detection and wrong undo matches.
   - `is_protected_system_path` (`src-tauri/src/commands/folder_icon.rs:275-337`) protects drive roots (`X:\`), `%SystemRoot%`, `%ProgramFiles%`, `Users`, and `$recycle.bin`, but does not guard POSIX root subtrees (`/`, `/System`, `/Library`, `/Applications`, `/usr`, `/etc`, `/var`, `/bin`, `/sbin`, `/proc`, `/sys`, `/dev`).
4. **Operation Journal Schema Coupling (`src-tauri/src/storage/db.rs:73-104, 231-248`):**
   - `operation_items` and `NewOperationItem` / `StoredOperationItem` hardcode Windows columns: `original_icon_resource`, `original_icon_index`, `original_desktop_ini_existed`, `original_desktop_ini_raw`, `original_folder_attrs`, `applied_desktop_ini_raw`, `original_portable_ico_existed`, and `original_portable_ico_raw`.
5. **Context Menu, Registry, COM DLL, and Sparse MSIX:**
   - `src-tauri/src/commands/context_menu.rs` manages `HKCU\Software\Classes` registry verbs (`RegCreateKeyExW`, `RegDeleteTreeW`) and invokes hidden PowerShell (`CREATE_NO_WINDOW`) for `Add-AppxPackage` / `Remove-AppxPackage` against `FolderPainterContextMenu`.
   - `src-tauri/shell-ext/` builds a Win32 COM STA surrogate DLL implementing `IExplorerCommand`, packaged via `src-tauri/msix/AppxManifest.xml`.
   - `src-tauri/windows/hooks.nsh` invokes `--context-register-classic` on install and `--uninstall-cleanup` on uninstall.
6. **Window Chrome, Fonts, and CLI Console Handling:**
   - `window_theme.rs:25-53`: Calls `DwmSetWindowAttribute` (`DWMWA_USE_IMMERSIVE_DARK_MODE`, gated under `#[cfg(target_os = "windows")]`); falls back cleanly to `window.set_theme(...)`.
   - `system_fonts.rs:3-50`: Uses DirectWrite (`DWriteCreateFactory`) under `#[cfg(windows)]`; has a stub returning `["Segoe UI", "Arial"]` on non-Windows. Real font enumeration on Linux (`fontconfig`) and macOS (`CTFontManagerCopyAvailableFontFamilyNames`) is not implemented yet.
   - `cli.rs:1555-1565`: Uses `AttachConsole(ATTACH_PARENT_PROCESS)` / `GetStdHandle` under Windows because `folderpainter.exe` uses `windows_subsystem = "windows"`. On macOS and Linux, GUI binaries share standard stdout/stderr streams directly.
7. **ICO-Centric Storage & UX Language:**
   - Managed library storage (`library_assets/`), `color_icons.rs`, `icon_convert.rs`, `icon_designer.rs`, `.folderpack` archive validation (`packs.rs`), and portable mode (`.folderpainter.ico`) standardize on Windows multi-resolution `.ico` containers and Windows 11 yellow-folder PNG geometry (`DEFAULT_WINDOWS_FOLDER_PNG`).
   - UI strings in `src/App.tsx`, `src/components/ContextMenuModal.tsx`, `src/components/MyLibraryTab.tsx`, `src/components/SettingsModal.tsx`, and `src/components/IconDesignerTab.tsx` assume Windows concepts ("Explorer", "Repair Icons", "Classic Mode", "Sparse MSIX", `desktop.ini`, `.folderpainter.ico`).

### 1.3 Reusable Platform-Independent Modules

The majority of FolderPainter's non-shell architecture is already portable pure Rust / TypeScript:

- **SQLite Persistence Core (`src-tauri/src/storage/{db.rs, library.rs, paths.rs}`):** `rusqlite` (`bundled`), WAL concurrency, migration framework (once `canonical_folder_key` and `operation_items` snapshot storage become platform-aware), `providers`, `icon_assets`, `icons`, `collections`, `collection_memberships`, `icon_usage`, and `installed_packs`. `dirs::data_local_dir()` resolves cleanly to `$XDG_DATA_HOME` on Linux and `~/Library/Application Support` on macOS.
- **Image Decoding, Tint Math, and Designer Compositor (`commands/{color_icons.rs, icon_convert.rs, icon_designer.rs, icon_import.rs}`):** `image` crate (`0.25`) decodes PNG/JPEG/WebP/BMP/ICO, applies HSL tinting (`tint_windows_folder`), composites cover/sticker/text layers, and generates PNG previews. Generating `.png` alongside or from `.ico` requires zero new Rust crates; `.icns` creation on macOS is small (either via `icns` crate or `NSImage`).
- **Providers, Security Policy, and `.folderpack` Ecosystem (`commands/{providers.rs, packs.rs, builtin_packs.rs, icon_library.rs}`):** `DownloadPolicy` (HTTPS-only, SSRF IP blocking, redirect validation, size limits, SHA-256 verification), static community index caching, and clean-room `developer-essentials` / `creative-media` / `personal-workspace` packs (`zip 9.9.0`).
- **Frontend UI & Localization (`src/`):** React 19, Tailwind CSS, Lucide icons, `i18n.tsx` / `zh.ts`, `SettingsModal`, `MyLibraryTab` progressive rendering, bounded `CachedIconImage` LRU cache, `PackModals`, and `useUpdater` (once capability/UX labels adapt by OS).

---

## 2. Linux Feasibility Analysis

**Core finding:** Linux has **no unified folder icon API**. Customization storage, icon format expectations, live refresh hooks, and context menu extensions depend entirely on the active desktop environment / file manager and whether the app is distributed natively (`.deb`/`.rpm`/AppImage) or containerized (Flatpak/Snap).

### 2.1 File Manager & Desktop Comparison

| Mechanism | GNOME Files (Nautilus) & MATE Caja | Cinnamon Nemo | KDE Plasma Dolphin | XFCE Thunar |
|---|---|---|---|---|
| **Icon Storage Mechanism** | Out-of-band binary DB in `$XDG_DATA_HOME/gvfs-metadata/` managed by `gvfsd-metadata` (`metadata::custom-icon` `file://` URI, or `metadata::custom-icon-name`) | Same GVfs `metadata::custom-icon` / `gio set` mechanism | In-folder hidden `.directory` INI file (`[Desktop Entry]`, `Type=Directory`, `Icon=...`) per Freedesktop Desktop Entry Spec | No native built-in arbitrary-folder icon picker; inconsistent `gvfs` metadata reading unless external thumbnailer (`tumbler-folder-thumbnailer` reading `.folder.png`) is installed |
| **Preferred Asset Format** | **PNG, SVG** (`gdk-pixbuf` + `librsvg`); `.ico` loads on distros with `gdk-pixbuf` ICO loader | **PNG, SVG**, `.ico` (`gdk-pixbuf`) | **PNG, SVG**, themed name (`QIcon`), `.ico` via Qt `qico` if present | **PNG, SVG** (via Tumbler if configured) |
| **Survives Same-FS Move/Rename?** | Yes, when moved through GVfs/Nautilus on the same filesystem (`gvfsd-metadata` tracks file move) | Yes (same-FS GVfs move) | Yes if `.directory` stays inside folder AND `Icon=` uses portable/synced path; breaks if `Icon=` points to stale external path | Only if `.folder.png` moves inside directory AND Tumbler plugin exists |
| **Survives Cross-Machine Sync / USB Copy?** | **No** (metadata lives outside the folder in `~/.local/share/gvfs-metadata/`) | **No** | **Partial** (`Icon=` path inside `.directory` breaks unless using relative/synced icon path; Dolphin treats custom standalone paths as absolute) | **Partial** (requires receiver to also run custom Tumbler thumbnailer) |
| **Existing Metadata Preservation** | High (unsetting `metadata::custom-icon` leaves emblems/zoom/other `gvfs` attributes intact) | High | High if `.directory` INI updater preserves `[Dolphin]` sort/view settings, comments, and unrelated groups (see PoC in Section 6) | Low (varies per thumbnailer setup) |
| **Live Refresh Behavior** | Overwriting target image in-place often leaves cached texture until toggling `metadata::custom-icon` empty -> URI or `nautilus -q` | Immediate on `gio set` URI change; cached on identical URI overwrite | Aggressive `icon-cache.kcache` & `ksycoca6` caching; requires touching `.directory` + D-Bus `org.kdelibs.kdirnotify /KDirNotify org.kde.KDirNotify.directoryUpdated` | Requires clearing `~/.cache/thumbnails/*` and `thunar -q` |
| **Context Menu Integration** | `nautilus-python` (`Nautilus.MenuProvider`, **breaking API v4.0** change in GNOME 43+ GTK4 dropping `window` arg) | Declarative `~/.local/share/nemo/actions/*.nemo_action` INI files (no Python/C required) | Declarative `~/.local/share/kio/servicemenus/*.desktop` INI files (Plasma 6 path; Plasma 5 used `kservices5/ServiceMenus/`) with `%f`/`%F` & `X-KDE-Submenu=` | Custom Actions (`~/.config/Thunar/uca.xml`), XML config instead of `.desktop` plugins |

### 2.2 Linux Packaging & Sandbox Blockers (Flatpak / Snap)

- **Flatpak isolation breaks GVfs metadata writes:** Inside a Flatpak sandbox, `gio set ... metadata::custom-icon` typically fails silently or returns `"Setting attribute not supported"` unless granted `--talk-name=org.gtk.vfs.Daemon`, `--talk-name=org.gtk.vfs.Metadata`, `--filesystem=xdg-run/gvfsd`, and broad filesystem access (`--filesystem=home`), and even then peer-context mismatches in `gvfsd-metadata` can cause failures.
- **Flatpak Nautilus blocks host extensions:** Nautilus installed via Flatpak does not load host `~/.local/share/nautilus-python/extensions/` plugins because Python runtime/bindings live outside the container.
- **Implication:** Any Linux build of FolderPainter must target native host packages (**AppImage**, **`.deb`**, **`.rpm`** compiled on an older GLIBC + WebKitGTK 4.1 base like Ubuntu 22.04/Debian 12) rather than relying on Flatpak/Snap portals (`xdg-desktop-portal` intentionally does not grant arbitrary metadata daemon IPC).

### 2.3 Linux Recursive Operations & Limitations

- Recursive traversal using `symlink_metadata()` safely prevents symlink loops (Linux lacks NTFS junctions, though bind mounts can still create directory cross-mount risks requiring `dev` / `ino` visited tracking via `std::os::unix::fs::MetadataExt`).
- **Practical issue on GNOME/Nautilus:** Applying icons recursively across 500+ folders performs 500+ IPC/daemon writes into `gvfsd-metadata` (non-transactional binary DB updates and no single Explorer-like `desktop.ini` snapshot). Multi-DE environments (e.g., KDE user launching Nautilus, or vice versa) ignore each other's customization format cleanly unless FolderPainter inspects the running desktop (`$XDG_CURRENT_DESKTOP`) and/or inspects both `.directory` and `gvfs` metadata.

---

## 3. macOS Feasibility Analysis

### 3.1 Finder Custom Folder Icon Architecture

1. **Public AppKit API (`NSWorkspace.shared.setIcon(_:forFile:options:)`):**
   - Official Cocoa mechanism in `AppKit` accepts an `NSImage?` and POSIX path, writes `.icns` resource data and Finder metadata, and clears custom icons when passed `nil`.
2. **Low-Level Filesystem Storage (`Icon\r`, `FinderInfo`, `ResourceFork`):**
   - For directories on APFS/HFS+, macOS cannot attach an ordinary data resource fork directly to a directory node. Instead, `NSWorkspace.setIcon` creates a hidden file literally named `Icon\r` (`0x49 0x63 0x6F 0x6E 0x0D`) inside the target directory holding icon resource data (`com.apple.ResourceFork`), AND sets the `kHasCustomIcon` (`0x0400`) bit inside the directory's 32-byte `com.apple.FinderInfo` extended attribute (`xattr`).
   - Legacy CLI helpers (`SetFile -a C` / `Rez`) live only in Xcode tools and are not appropriate runtime dependencies for end-user apps.
3. **Inspection vs. Default Icon Trap:**
   - Calling `NSWorkspace.shared.icon(forFile:)` returns a rendered `NSImage` for **every** folder, customized or not. To verify whether a folder actually has a custom icon and snapshot it for exact undo/restore, FolderPainter must inspect:
     - `com.apple.FinderInfo` xattr (`kHasCustomIcon` bit `0x0400`),
     - Presence and raw bytes + `com.apple.ResourceFork` of `<folder>/Icon\r`, and
     - Modern macOS Tahoe (macOS 26+) metadata attribute `com.apple.icon.folder#S` (`XATTR_FLAG_SYNCABLE` JSON dictionary `{"sym": ...}` / `{"emoji": ...}` created by Finder's native "Customize Folder..."), which `NSWorkspace.icon(forFile:)` does not natively surface!
4. **Finder Visual Refresh Quirks:**
   - Finder caches folder icons heavily (`iconservicesd` / QuickLook cache). After `setIcon` or passing `nil`, Finder frequently delays redrawing open windows until `NSWorkspace.shared.noteFileSystemChanged(_:)` or folder timestamp/touch triggers run, and orphaned `Icon\r` files occasionally linger on non-APFS volumes unless cleaned up explicitly.

### 3.2 Filesystem, Cloud, Privacy (TCC), and Extension Constraints

- **Non-Apple Filesystems (`exFAT`, `FAT32`, `SMB`):** Do not natively store Apple resource forks; Finder falls back to writing `Icon\r` and `._Icon\r` AppleDouble sidecar files, which appear as broken `Icon?` artifacts when drives move to Windows/Linux and frequently fail clean restoration via `setIcon(nil)`.
- **iCloud Drive Syncing:** `cloudd` does not reliably synchronize legacy `Icon\r` + `FinderInfo` custom icons across Macs and can overwrite or cause icon "flapping" inside Desktop/Documents if iCloud Desktop & Documents sync is enabled.
- **TCC Privacy Prompts & Sandbox:** Accessing `~/Desktop`, `~/Documents`, `~/Downloads`, iCloud Drive, or external volumes triggers macOS TCC (`Privacy & Security -> Files and Folders`) permission prompts. A **Mac App Store** App Sandbox blocks arbitrary folder customization cleanly unless the user repeatedly selects every parent tree via `NSOpenPanel` (Security-Scoped Bookmarks). Outside the Mac App Store, the main app can disable App Sandbox under Hardened Runtime, though TCC prompts still apply.
- **Finder Context Menus (`FIFinderSync` & Quick Actions):**
  - `FIFinderSync` (`FinderSync` framework) **is still subject to strict App Extension App Sandbox enforcement even on Developer ID apps**.
  - A Finder Sync extension only displays context menu items inside URLs registered on `FIFinderSyncController.default().directoryURLs`, does not auto-cover `/`, requires enumerating mounted volumes + mount notifications (`NSWorkspace.didMountNotification`), requires the user to manually enable the extension under **System Settings -> General -> Login Items & Extensions -> Finder Extensions**, communicates asynchronously with the main app via **App Groups**, and cannot arbitrarily rewrite unrelated disk paths from inside the extension sandbox itself. Moreover, Apple treats `FinderSync` primarily as a legacy sync-client status framework (`FileProvider` / `NSFileProviderItemDecorating` handles sync badges/decorations in modern macOS).
  - Implementing a Swift/Objective-C `.appex` sidecar inside `Contents/PlugIns/` embedded into Tauri's `.app` bundle (with inner-to-outer code signing + matching App Group entitlements + PlugInKit registration) introduces high Xcode build and signing complexity.

### 3.3 Code Signing, Notarization, and Gatekeeper Reality

- Under modern macOS (macOS Sequoia 15+ and Apple Silicon ARM64), unsigned or ad-hoc (`-`) signed apps face severe Gatekeeper restrictions: Sequoia removed direct "Open Anyway" right-click overrides cleanly, pushing users into *System Settings -> Privacy & Security* or reporting *"app is damaged and can't be opened"*.
- **Mandatory for usable distribution & `tauri-plugin-updater`:** A paid **Apple Developer Program membership ($99/year)** for a `Developer ID Application` certificate, Hardened Runtime (`entitlements.plist`), CI notarization via `xcrun notarytool`, and ticket stapling (`xcrun stapler staple`). Unsigned `.app.tar.gz` update bundles fail Gatekeeper verification upon relaunch, breaking seamless auto-updates.

---

## 4. Proposed Cross-Platform Architecture

To avoid polluting the existing Windows backend or creating leaky UI abstractions, FolderPainter should isolate platform customization behind a narrow backend trait while keeping storage, library management, `.folderpack`, and image composition shared.

### 4.1 Workspace & Module Layout

```text
src-tauri/
├── Cargo.toml                  # Move `windows = "0.60"` under `[target.'cfg(windows)'.dependencies]`
├── tauri.conf.json             # Cross-platform core config (no PowerShell beforeBuildCommand)
├── tauri.windows.conf.json     # Windows hooks: `build:context-menu`, NSIS hooks, WiX, COM resources
├── tauri.linux.conf.json       # deb/rpm/AppImage dependencies (libwebkit2gtk-4.1-0, gio check)
├── tauri.macos.conf.json       # hardenedRuntime, entitlements.plist, minimumSystemVersion
└── src/
    ├── platform/
    │   ├── mod.rs              # PlatformCapabilities, FolderIconBackend trait, OS dispatch
    │   ├── windows.rs          # Existing desktop_ini.rs + attributes.rs + notify.rs + ExtractIconExW
    │   ├── linux/
    │   │   ├── mod.rs          # DE detection ($XDG_CURRENT_DESKTOP), conflict & repair logic
    │   │   ├── kde_directory.rs# .directory KConfig parser/writer + KDirNotify D-Bus refresh
    │   │   └── gvfs_gio.rs     # gio CLI / libgio FFI (metadata::custom-icon) + cache refresh
    │   └── macos/
    │       ├── mod.rs          # objc2/appkit NSWorkspace + xattr inspection + APFS/SIP guards
    │       └── icns.rs         # High-res PNG / ICNS materialization from canonical library assets
    ├── commands/               # Delegates apply/restore/inspect/refresh/repair/context_menu to `platform`
    └── storage/                # Generalized SQLite v5 journal + platform-aware `canonical_folder_key`
```

### 4.2 Adapted Backend Trait (`FolderIconBackend`)

Adapting the illustrative trait directly to FolderPainter's operation journal (`src-tauri/src/commands/undo.rs`), path safety guards, and asset store yields:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatformBackendKind {
    WindowsDesktopIni,
    LinuxKdeDirectory,
    LinuxGvfsMetadata,
    MacOsFinderIcon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub backend: PlatformBackendKind,
    pub supports_recursive: bool,
    pub supports_portable_mode: bool,
    pub supports_native_context_menu: bool,
    pub supports_shell_cache_repair: bool,
    pub preferred_asset_format: &'static str, // "ico" | "png" | "icns"
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformFolderSnapshot {
    pub backend: PlatformBackendKind,
    pub existing_icon_ref: Option<String>,
    /// Opaque serialized per-platform state (e.g. raw desktop.ini + attrs + .folderpainter.ico on Windows;
    /// raw .directory bytes on KDE; metadata::custom-icon + custom-icon-name on GNOME;
    /// FinderInfo + Icon\r/ResourceFork + com.apple.icon.folder#S on macOS).
    pub state_payload_json: String,
}

pub trait FolderIconBackend: Send + Sync {
    fn capabilities(&self) -> PlatformCapabilities;
    fn canonical_folder_key(&self, path: &Path) -> String;
    fn is_protected_system_path(&self, path: &Path) -> bool;
    fn is_symlink_or_junction(&self, path: &Path) -> bool;

    fn inspect(&self, folder: &Path) -> Result<Option<String>, String>;
    fn preview_current(&self, folder: &Path) -> Result<FolderIconPreview, String>;
    fn capture_snapshot(&self, folder: &Path) -> Result<PlatformFolderSnapshot, String>;

    fn apply(
        &self,
        folder: &Path,
        asset: &ResolvedPlatformAsset,
        portable: bool,
    ) -> Result<(), String>;
    fn restore_default(&self, folder: &Path) -> Result<(), String>;
    fn restore_snapshot(&self, folder: &Path, snapshot: &PlatformFolderSnapshot) -> Result<(), String>;
    fn refresh(&self, folder: &Path, recursive_hint: bool) -> Result<(), String>;
    fn repair_shell_cache(&self) -> Result<String, String>;
}
```

### 4.3 Critical Non-Leaky Design Rules

1. **Canonical Master Asset Storage:** Keep `library_assets/<sha24>.ico` compatibility on Windows, and store or lazily materialize a **256x256 (or 512x512) PNG sidecar/derived cache** using the already-bundled `image` crate (`validate_ico_container` already extracts the largest RGBA frame). Linux `Icon=` / `metadata::custom-icon` receives a crisp PNG path (never forcing Linux users to manage `.ico`), while macOS converts the RGBA frame into an `NSImage` / `.icns`.
2. **Database Schema v5 Migration (`storage/db.rs`):**
   - Replace hardcoded Windows columns in `operation_items` with `backend_kind TEXT NOT NULL DEFAULT 'windows_desktop_ini'` and `platform_snapshot_json TEXT` (while retaining backwards-compatible reads of v1-v4 Windows rows so zero user undo history is lost).
   - Delegate `canonical_folder_key` per OS: preserve slashes and **exact UTF-8 case** on case-sensitive Linux filesystems; lowercase only on Windows and case-insensitive macOS APFS volumes (checked via `pathconf` / volume capabilities or `stat`).
3. **Avoid Premature Context-Menu Abstraction:** Do not invent one cross-platform shell extension DSL attempting to drive COM `IExplorerCommand`, `kio/servicemenus`, `nautilus-python`, `.nemo_action`, and `FIFinderSync` identically. Instead, have `ContextMenuCapabilities` query what the active OS/DE natively supports and hide or disable unsupported controls gracefully (e.g., show "Open Service Menu Installer" on KDE/Nemo vs. "Windows Explorer Settings" on Windows, and explain limitations cleanly on XFCE/Wayland/macOS).

---

## 5. Feature Compatibility Matrix

Legend: **Full** = native, deterministic, reliable; **Partial** = works with documented OS/DE/filesystem caveats; **Unsupported** = not natively viable cleanly without brittle workarounds; **Unverified** = designed from primary docs, not yet executed on target hardware/OS VM.

| Feature | Windows 10/11 (Current) | Linux - KDE Plasma (Native pkg) | Linux - GNOME / Cinnamon (Native pkg) | Linux - XFCE / Flatpak | macOS (Developer ID + APFS) |
|---|---|---|---|---|---|
| **Custom colors (HSL generator)** | Full (implemented) | Partial (Unverified; would export PNG + optional Linux-styled folder base) | Partial (Unverified; PNG output) | Partial (PNG output; Flatpak sandbox blocks target metadata) | Partial (Unverified; `NSImage` / `.icns` + macOS folder base) |
| **Imported icons (ICO/PNG/JPG/WebP/BMP)** | Full (implemented) | Full (UI/SQLite portable; PNG/SVG preferred for KDE apply) | Full (UI/SQLite portable; PNG/SVG preferred) | Full (library import works; apply limited) | Partial (requires `.ico` -> `.icns`/`NSImage` transcode cleanly) |
| **Generated icons (Designer)** | Full (implemented) | Partial (Unverified; needs `fontconfig` system font list + Linux/neutral folder template) | Partial (Unverified; `fontconfig` needed) | Partial | Partial (Unverified; `CoreText` font list needed; macOS Tahoe visual clash with classic 2D PNGs) |
| **Personal Library (SQLite, tags, collections, favorites)** | Full (implemented) | Full (reusable core; `dirs::data_local_dir`) | Full (reusable core) | Full (if not Flatpak-restricted on host paths) | Full (reusable core; TCC affects target folder paths, not app data) |
| **Icon Packs (`.folderpack` import/export/community)** | Full (implemented) | Full (extracts PNG frames from `.ico` entries on apply; zero pack format change) | Full | Partial (library works) | Full (PNG/ICNS transcode on apply) |
| **Folder icon application** | Full (`desktop.ini` + attributes) | Partial / Unverified (`.directory` INI; caching caveats) | Partial / Unverified (`gio` `metadata::custom-icon`; non-portable across partitions/sync) | Unsupported (Thunar lacks native per-folder arbitrary icon; Flatpak blocks `gvfsd-metadata`) | Partial / Unverified (`NSWorkspace.setIcon` writes `Icon\r` + `FinderInfo`; fails cleanly on FAT/exFAT & flaps on iCloud) |
| **Recursive application** | Full (bounded depth, junction-safe, SQLite journal) | Partial / Unverified (feasible across `.directory`; needs device/inode loop guards) | Partial / Unverified (hundreds of `gio` DB calls risk `gvfsd-metadata` lag) | Unsupported | Partial / Unverified (TCC permission stalls on protected roots; slow `Icon\r` per folder + Finder cache lag) |
| **Exact restoration** | Full (bytes + attributes + `.folderpainter.ico`) | Full / Unverified at DE level (bytes/file-level proved in PoC; live cache clear needed) | Partial / Unverified (`metadata::custom-icon` unset only; fails if URI overwritten) | Unsupported | Partial / Unverified (must snapshot `FinderInfo`, `Icon\r`/`ResourceFork`, AND Tahoe `com.apple.icon.folder#S`) |
| **Context menus** | Full (Classic HKCU + Win11 `IExplorerCommand` DLL) | Full / Unverified (`kio/servicemenus/*.desktop` supports submenus + multi-select) | Partial (`nemo_action` clean; Nautilus 43+ requires fragile `nautilus-python` v4) | Unsupported (no universal XDG file-manager extension API) | Partial / Unverified (`FIFinderSync` requires Xcode `.appex`, App Sandbox, volume enumeration, manual user opt-in, & $99 Developer ID) |
| **Headless CLI** | Full (`folderpainter-cli.exe` + GUI console attach) | Full (trivial POSIX binary reusing shared core; native stdout) | Full (native stdout) | Partial (CLI fails cleanly inside Flatpak container without host escape) | Full (native POSIX CLI; subject to TCC Desktop/Documents prompt when invoked outside Terminal permissions) |
| **Undo and redo** | Full (SQLite WAL v4 journal) | Full / Unverified (with Schema v5 generic snapshot & case-sensitive `canonical_folder_key`) | Partial / Unverified (depends on `gvfsd-metadata` staying in sync externally) | Unsupported | Partial / Unverified (broken if iCloud/exFAT alters `Icon\r` externally) |
| **Portable icons** | Full (`.folderpainter.ico` + relative `desktop.ini`) | Unsupported natively (Freedesktop `Icon=` expects absolute path or theme name; relative paths vary/fail in Dolphin) | Unsupported (`metadata::custom-icon` mandates `file:///abs/path`) | Unsupported | Unsupported (`Icon\r` embeds icon inside folder automatically, creating unwanted visible `Icon?` clutter on Windows/Linux shares) |
| **Automatic updates** | Full (`tauri-plugin-updater` Minisign + NSIS/WiX) | Partial (`AppImage` supports self-update; `.deb`/`.rpm` rely on distro apt/dnf repos, not Tauri in-app updater) | Partial (`AppImage` yes; `.deb`/`.rpm` no) | Partial | Full **only if** Developer ID signed + Notarized + `$99/yr` cert; unsigned `.app.tar.gz` blocked by Gatekeeper |

---

## 6. Proof-of-Concept Findings

Because this audit runs on a **Windows 11 host** without local Linux desktop sessions (`gvfsd-metadata`, Dolphin) or macOS AppKit hardware, runtime desktop shell validation could not be executed. However, a deterministic file-layer proof of concept for KDE Dolphin was built and executed cleanly:

### 6.1 Verified Isolated File-Layer PoC: KDE `.directory` (`docs/examples/kde_directory_poc.rs`)

- **Location:** [kde_directory_poc.rs](file:///d:/Projects/My%20Repositoris/FolderPainter/docs/examples/kde_directory_poc.rs) (standalone `std`-only Rust file in `docs/examples/`, zero changes to `src-tauri/`).
- **Verified Behaviors (compiled and run via `rustc --edition 2024 --test` into `%TEMP%`: `2 passed, 0 failed` in `0.02s`):**
  1. `read_directory_icon`: Parses `[Desktop Entry]` `Icon=` entries accurately.
  2. `capture_snapshot` + `apply_directory_icon`: Captures raw pre-existing `.directory` bytes, atomically writes `Type=Directory` and `Icon=<target>` via temp file + rename, and preserves unrelated user comments (`# User Dolphin preferences`) and KConfig sections (`[Dolphin]`, `SortRole=modificationtime`, `ViewMode=1`).
  3. `restore_snapshot`: Restores exact byte-for-byte `.directory` contents if one pre-existed, or deletes the `.directory` file completely if none existed before.
- **Unverified Runtime Remainder:** Live KDE Plasma D-Bus cache invalidation (`qdbus org.kdelibs.kdirnotify /KDirNotify org.kde.KDirNotify.directoryUpdated "file://..."`) and icon asset rendering in Dolphin `QIcon` require execution inside a real KDE Plasma session.

### 6.2 Reference Implementation Sketches (Not Compiled on Windows Host)

- **GNOME / Cinnamon (`gvfs_gio.rs` design):**
  - Inspect: `gio info -a "metadata::custom-icon,metadata::custom-icon-name" <folder>` (or `gio::File::query_info` via `gtk-rs` `gio` crate to avoid spawning subprocesses in recursive batches).
  - Apply: Write URI `metadata::custom-icon = file://<path_to_png>` using `g_file_set_attribute_string`. If target image overwrites a cached path, unset and re-set attribute to nudge GVfs cache reload.
  - Restore: Snapshot both `metadata::custom-icon` and `metadata::custom-icon-name` strings prior to apply; restore previous string or `gio set -t unset` when neither existed.
- **macOS (`finder_icon.rs` Swift / `objc2` design):**
  - Inspect / Snapshot: Check `com.apple.FinderInfo` xattr bit `kHasCustomIcon` (`0x0400`), read `<folder>/Icon\r` bytes + `com.apple.ResourceFork` if present, AND check `com.apple.icon.folder#S` xattr (macOS Tahoe JSON). Do **not** infer custom state from `NSWorkspace.icon(forFile:)`.
  - Apply / Clear: Call `NSWorkspace.shared.setIcon(nsImage, forFile: path, options: [])` (or `nil` to clear), clear conflicting `com.apple.icon.folder#S` only if captured in snapshot, and call `NSWorkspace.shared.noteFileSystemChanged(path)` to prompt Finder redraw.
  - Guardrails: Reject folders under SIP paths (`/System`, `/usr`, `/bin`, `/sbin`), detect non-APFS/HFS+ (`exFAT`/`FAT32`) and iCloud paths (`Mobile Documents`) with clear warnings before mutating.

---

## 7. Maintenance, Cost, and Hardware Assessment

| Factor | Linux Port | macOS Port |
|---|---|---|
| **Implementation Complexity** | **Medium-High:** Refactor `Cargo.toml` / `tauri.conf.json`, generalize SQLite v5 journal & case-sensitive keys, implement two distinct backends (KDE `.directory` + `KDirNotify`, GNOME/Cinnamon `gio`), add PNG asset materialization, add `fontconfig` enumeration, and author `.desktop` / `.nemo_action` / `nautilus-python` integration + `.deb`/`.rpm`/`AppImage` build pipeline | **High:** Same core refactor plus `.icns`/`NSImage` FFI bridge (`objc2`/`CoreGraphics`/`CoreText`), dual xattr (`FinderInfo` + `ResourceFork` + `com.apple.icon.folder#S`) snapshot engine, TCC/SIP/exFAT/iCloud edge-case UX, embedded Swift Xcode `FIFinderSync` `.appex` target, App Groups IPC, and inner-to-outer `codesign` + `notarytool` CI scripts |
| **Hardware & CI Requirements** | Free `ubuntu-latest` GitHub Actions runners + local Linux VMs (Fedora KDE + Ubuntu GNOME + Linux Mint Cinnamon for manual DE verification) | **Physical Mac (Apple Silicon) mandatory** for Xcode `.appex` debugging, notarization testing, and virtualization (Apple SLA prohibits macOS VMs on non-Apple hardware); GitHub Actions `macos-latest` runners cost ~10x standard Linux runner minutes on private/over-quota repos |
| **Direct Annual Financial Cost** | **$0/year** (no mandatory App Store or OS signing tax for `.deb`/`.rpm`/AppImage + Minisign updater) | **Minimum $99 USD/year recurring** for Apple Developer Program (`Developer ID Application` + Notarization) so Gatekeeper and `tauri-plugin-updater` work without users fighting System Settings |
| **Ongoing Maintenance Burden** | **Medium-High:** Must track GNOME GTK4/`nautilus-python` breakages, Plasma 6 KIO/QIcon cache changes, Wayland vs X11 quirks, and Flatpak user support tickets explaining sandbox restrictions | **High:** Every annual macOS release tightens TCC, Gatekeeper, and legacy Finder APIs (exemplified by macOS Sequoia Gatekeeper lockdown and Tahoe `com.apple.icon.folder#S` shift away from `Icon\r`) |
| **Real User Need** | **Moderate-High** among KDE/GNOME power users; KDE supports `.directory` natively per folder but lacks batch/designer/pack workflows; GNOME/XFCE lack friendly built-in folder tinting | **Low-Moderate**; macOS historically offers drag-paste inside *Get Info*, and modern macOS Tahoe introduces built-in right-click folder color/SF Symbol/emoji theming synced natively via iCloud (`com.apple.icon.folder#S`) |

---

## 8. Go / No-Go Recommendations and Safe Roadmap

### 8.1 Platform Verdict

1. **Windows 10 / 11 - Retain as Tier-1 Primary Platform (Continue)**
   - Deep integration (`desktop.ini`, `IExplorerCommand` Sparse MSIX, Classic `HKCU` fallback, portable `.folderpainter.ico`, Minisign updater, NSIS/MSI) is stable, tested, and differentiates cleanly on Windows.
2. **Linux - Conditional GO (Deferred Secondary Track, Scoped to Native Packages on KDE Plasma + GNOME/Cinnamon)**
   - **Recommended first non-Windows port** once core Windows decoupling is complete, because `.directory` and `gio` solve real UX gaps with **$0 signing fees** and straightforward CI on `ubuntu-latest`.
   - **Strict Scope Guardrails:** Ship **AppImage / `.deb` / `.rpm` only** initially (do **not** target Flatpak/Snap until upstream GVfs portals mature), explicitly support **KDE Plasma (Dolphin)** and **GNOME / Cinnamon (Nautilus/Nemo)** first, treat XFCE Thunar as unsupported/experimental, and never claim portable cross-machine icons on GNOME `gvfs`.
3. **macOS - NO-GO for Full Port at This Stage (Hold / Re-evaluate Only with Dedicated Budget & Scope)**
   - **Rationale:** Recurring **$99/year** Apple Developer ID + Apple Silicon hardware requirement, `FIFinderSync` extension sandbox constraints & Apple's transition toward FileProvider/Tahoe `com.apple.icon.folder#S`, iCloud Drive / exFAT `Icon\r` instability, TCC consent friction on recursive runs, and diminishing marginal value against macOS native Tahoe folder customization make a full macOS port disproportionately expensive relative to maintainability.

### 8.2 Recommended Implementation Sequence (Zero Risk to Windows)

1. **Phase 6.1 - Non-Breaking Windows Decoupling Refactor (Windows stays shippable at every commit):**
   - Move `windows = "0.60"` under `[target.'cfg(windows)'.dependencies]` in `src-tauri/Cargo.toml`.
   - Split `tauri.conf.json` Windows PowerShell hooks & NSIS/WiX bundle blocks into `tauri.windows.conf.json`.
   - Introduce `FolderIconBackend` trait + `WindowsDesktopIniBackend` wrapper cleanly, migrate `operation_items` to SQLite v5 (`backend_kind` + `platform_snapshot_json` preserving v1-v4 history), and add derived 256px PNG cache emission beside `library_assets/<sha>.ico`.
   - Make UI terminology capability-driven (`capabilities.context_menu_supported`, `capabilities.portable_mode_supported`, OS-neutral wording when non-Windows).
2. **Phase 6.2 - Linux Prototype & Verification Milestone (Only if pursuing Linux):**
   - Implement `LinuxKdeDirectoryBackend` (`.directory` + `KDirNotify` D-Bus + Dolphin Service Menu `.desktop` generator) and `LinuxGvfsBackend` (`gio` + Nemo `.nemo_action` / Nautilus 4.0 extension), plus case-sensitive `canonical_folder_key` and `fontconfig` font enumeration.
   - Establish automated `ubuntu-latest` CI compilation + unit tests AND mandatory manual verification checklists across real **Kubuntu / Fedora KDE (Plasma 6)** and **Ubuntu GNOME / Linux Mint Cinnamon** VMs before any release artifact ships.
3. **Phase 6.3 - Re-evaluate macOS Only If Triggered By Demand:**
   - Revisit macOS only if sustained user demand justifies acquiring Apple Silicon CI/test hardware and maintaining an annual Apple Developer ID certificate, potentially starting as a minimal GUI + APFS-only `NSWorkspace.setIcon` utility **without** a `FIFinderSync` context-menu extension unless essential.

---

## 9. Primary-Source References

1. **Freedesktop.org Desktop Entry Specification (`Type=Directory`, `.directory`, `Icon=`):**
   - https://specifications.freedesktop.org/desktop-entry-spec/latest/
2. **KDE Developer Documentation (Creating Dolphin Service Menus, `~/.local/share/kio/servicemenus/`):**
   - https://develop.kde.org/docs/apps/dolphin/service-menus/
3. **GTK / GNOME GIO API Documentation (`gio`, GVfs metadata attributes `metadata::custom-icon`):**
   - https://docs.gtk.org/gio/
4. **Apple Developer Documentation (`NSWorkspace` & `setIcon(_:forFile:options:)`):**
   - https://developer.apple.com/documentation/appkit/nsworkspace
5. **Apple Developer Documentation (`FinderSync` / `FIFinderSync` framework):**
   - https://developer.apple.com/documentation/findersync
6. **Apple Developer Documentation (Notarizing macOS Software Before Distribution):**
   - https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution
7. **FolderPainter Codebase References Audited:**
   - `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `package.json`, `src-tauri/windows/hooks.nsh`, `src-tauri/msix/AppxManifest.xml`, `src-tauri/src/shell/{attributes.rs, desktop_ini.rs, notify.rs}`, `src-tauri/src/commands/{context_menu.rs, folder_icon.rs, undo.rs, icon_repair.rs, window_theme.rs, system_fonts.rs, icon_convert.rs}`, `src-tauri/src/storage/db.rs`, `src-tauri/src/cli.rs`, and [kde_directory_poc.rs](file:///d:/Projects/My%20Repositoris/FolderPainter/docs/examples/kde_directory_poc.rs).
