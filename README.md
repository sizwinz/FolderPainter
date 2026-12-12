<div align="center">

<img src="docs/logo.png" alt="FolderPainter Logo" width="108" height="108" style="margin-bottom: 8px;" />

# FolderPainter

Modern Windows folder customization studio built with **Tauri 2**, **Rust**, **React 19**, and **TypeScript**. Organize your personal icon library with collections, favorites, and Explorer menu pins, customize individual folders or directory trees with clean-room 3D presets, content-validated bulk `.ico`/raster imports, a layer-based icon designer, portable `.folderpainter.ico` icons, and crash-recoverable SQLite history.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D6.svg)](https://microsoft.com/windows)
[![Tauri](https://img.shields.io/badge/Tauri-2.0-FFC131.svg)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.75%2B-DEA584.svg)](https://rust-lang.org)
[![React](https://img.shields.io/badge/React-19-61DAFB.svg)](https://react.dev)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.0%2B-3178C6.svg)](https://typescriptlang.org)
[![Tailwind CSS](https://img.shields.io/badge/Tailwind%20CSS-4.0-38B2AC.svg)](https://tailwindcss.com)

<br />

https://github.com/user-attachments/assets/18f31f7d-226a-4987-b7fc-198c3ee6c53d

<img src="docs/screenshot.png" alt="FolderPainter Desktop Application" width="100%" style="border-radius: 12px; box-shadow: 0 8px 30px rgba(0,0,0,0.12);" />

</div>

---

## Overview

**FolderPainter** is an open-source MIT-licensed Windows desktop utility for customizing folder appearances through native Windows Shell configuration (`SetFileAttributesW`, UTF-16LE `desktop.ini`, `SHChangeNotify`) and optional Explorer right-click integration (`IExplorerCommand` for Windows 11 and Registry SubCommands for Windows 10/Classic mode).

### Key Capabilities & Guarantees

- **Local-First Personal Icon Library (`My Library`):** Full local ownership of saved icons across custom collections, favorites, recently used history, Explorer-pinned shortcuts, content-addressed SHA-256 deduplication, and offline-first provider controls without telemetry or mandatory external APIs. (Optional GitHub Releases update checks use HTTPS when online.)
- **Clean-Room MIT Artwork & Dynamic Online Gallery:** All built-in 3D folder templates, 13 color presets, and 8,088 offline icons are generated locally or packaged under permissive open-source licenses. Proprietary FolderIco binaries are excluded from this repository; `Icons & Packs -> 5,000+ Gallery` loads illustrated third-party gallery artwork dynamically over HTTPS with SSRF/redirect/payload validation and 24-hour caching. See [`docs/third-party-assets.md`](docs/third-party-assets.md).
- **Safe Multi-Directory Operations & Recovery:** Recursive folder apply/restore operations are not claimed to be filesystem-atomic across separate directories; instead, FolderPainter writes a pre-mutation per-directory snapshot journal into transactional SQLite (`WAL` + `BEGIN IMMEDIATE`), automatically rolls back modified directories on partial failures or cancellation, detects unfinished crash-interrupted operations on restart, and skips NTFS junctions/symlinks and protected system roots.
- **Exact Per-Folder Undo, Redo & Conflict Checks:** Recursive undo restores each directory's individual previous `desktop.ini` raw bytes, non-icon metadata (`[ViewState]`, `LocalizedResourceName`, comments), and original directory attributes. Selective undo detects newer active history conflicts or external edits on disk before overwriting.
- **Shared GUI & Headless CLI State:** Both the Tauri desktop app, the companion console executable (`folderpainter-cli.exe`), and headless CLI flags share the same SQLite WAL database (`%LOCALAPPDATA%\com.folderpainter.app\folderpainter.db`).

---

## Core Features

### 1. My Library & Collections
- **Personal Icon Workspace:** Browse All Saved Icons, Favorites, Recently Used, Explorer Pinned, Imported Icons, and Studio/Preset icons with search, filtering, sorting, multi-select bulk actions, and accessible keyboard navigation.
- **Collections Without Duplication:** Create, rename, describe, reorder, and safely delete custom collections while assigning any icon to multiple collections backed by deduplicated SHA-256 storage (`%LOCALAPPDATA%\com.folderpainter.app\library_assets\`).
- **Content-Validated Bulk & Directory Importing:** Drag-and-drop or browse multiple `.ico`, PNG, JPG, JPEG, WebP, or BMP files or entire folders (with optional recursive scan, subfolder-to-collection preservation, pre-import previews, duplicate detection, cancellation, and NTFS junction protection). Valid multi-resolution `.ico` containers are preserved verbatim.
- **Conservative Lifecycle & Non-Destructive Migration:** Clearing disposable caches or deleting collections never deletes applied `.ico` files. Metadata removal checks active undo/redo history and pins first. Includes one-click non-destructive discovery of pre-v0.3.0 icons without changing existing `desktop.ini` file paths.
- **Optional Portable Folder-Icon Mode:** Toggle `Portable (.folderpainter.ico)` in the sidebar to copy a hidden+system `.folderpainter.ico` inside each target folder using a relative `IconResource=.folderpainter.ico,0` path with full Undo, Redo, and Restore support.

### 2. Color & HSL Studio
- **13 Clean-Room Color Presets:** Built-in Windows-style folder color presets rendered from our original MIT-licensed 3D template, with one-click Save to Library.
- **Dynamic HSL Wheel:** Generate multi-resolution `.ico` icons (16px, 32px, 48px, 256px) for any Hue, Saturation, and Lightness combination and save them straight to My Library.

### 3. Custom Icon Designer
- **Layered Folder Composition & Exact Parity:** Toggle layer visibility independently across `Base Folder`, `Cover Image`, `Sticker / Badge`, and `Text & Badge` with 1:1 coordinate parity between live SVG preview and compiled multi-resolution `.ico` output.
- **Cover Masking, Offline Stickers & DirectWrite Fonts:** Mask local images onto the front pocket (`Cover`, `Contain`, `Custom`), combine searchable Unicode emojis (`Segoe UI Emoji`), ISC `lucide-react` developer badges, or DirectWrite system fonts offline, position with pointer handles or keyboard arrows (`Shift` = 10px, `+`/`-` scale, `R` reset), apply reusable presets, and reload saved editable designs (`design_json`) from My Library.

### 4. Settings, Localization, Explorer Integration & Ecosystem
- **Unified Settings & Localization (`en` / `zh-CN`):** Configure Light/Dark/Follow-System themes, English or Simplified Chinese (`简体中文`), default workspace, startup update policy, import/confirmation defaults, offline provider lock, disposable cache stats, Reduced Motion, High-Contrast Focus rings, and global keyboard shortcuts (`Ctrl+,`, `Ctrl+Z`, `Ctrl+Y`, `Ctrl+1..4`).
- **Open Icon-Pack & 8,000+ Icon Catalog (`Icons & Packs`):** Browse **8,088 built-in offline folder icons** (`Tabler Icons` MIT + `Lucide Icons` ISC) rendered live onto any folder color, opt into **25,000+ additional online open-source icons** (`api.iconify.design` MIT/ISC/Apache-2.0 sets with strict SVG geometric sanitization), or create, validate, import, update, detach, hide, uninstall, and share portable `.folderpack` icon collections (`docs/icon-pack-format.md`, `docs/creating-icon-packs.md`).
- **Provider Abstraction & Offline Lock:** Manage built-in MIT presets and authorized providers independently, keep optional Iconify Online Sets and Community Catalogs locked behind `Offline Lock` (`disable_all_online_providers = true`) while `5,000+ Gallery` stays accessible when opened in `Icons & Packs`, and clear disposable caches safely without breaking applied folders. See [`docs/privacy-and-network.md`](docs/privacy-and-network.md).
- **Customizable Explorer Context Menu (`IExplorerCommand` + Classic HKCU):** Configure integration mode (`Classic`, `Windows 11 Top-Level`, or `Disabled`), reorder sections (`Pinned Icons`, `Favorites`, `Recent Icons`, `Color Presets`, `Folder Actions`), customize pin display titles, sync favorites optionally, adjust limits, detect relocated executables or missing pinned assets, and trigger `Import Icon` directly from Explorer without network or database overhead during menu enumeration.
- **Public Automation CLI (`folderpainter-cli.exe` & `FolderPainter.exe`):** Full scriptable interface supporting folder painting/restore, `--validate-pack`, `--import-pack`, `--list-packs`, `--export-pack`, `--json`, and Nilesoft Shell configuration recipes. See [`docs/cli-and-shell-integration.md`](docs/cli-and-shell-integration.md).
- **Desktop.ini Hardening & Cache Repair:** Reads UTF-8, UTF-8 BOM, UTF-16LE/BE BOM, and legacy Windows ANSI (`CP_ACP`) encodings; supports comma-containing paths, relative icon paths, `.dll`/`.exe` resource indices, legacy `IconFile`/`IconIndex`, atomic UTF-16LE BOM writes via `ReplaceFileW`, and Explorer icon cache repair.

---

## Documentation Index

- [`docs/installation-and-updates.md`](docs/installation-and-updates.md): Supported Windows versions, NSIS vs MSI installers, WebView2 bootstrapper, SmartScreen guidance, Minisign vs Authenticode signing, and update recovery.
- [`docs/troubleshooting.md`](docs/troubleshooting.md): Explorer icon cache fixes, Windows 11 Developer Mode vs Classic context menus, SmartScreen, conflict prompts, and offline import errors.
- [`docs/privacy-and-network.md`](docs/privacy-and-network.md): Local storage paths, offline guarantees, optional HTTPS endpoints, and security policy.
- [`docs/library-architecture.md`](docs/library-architecture.md): SQLite WAL Schema v4, asset durability rules, and deduplication design.
- [`docs/cli-and-shell-integration.md`](docs/cli-and-shell-integration.md): Headless CLI reference and Nilesoft Shell integration.
- [`docs/icon-pack-format.md`](docs/icon-pack-format.md) & [`docs/creating-icon-packs.md`](docs/creating-icon-packs.md): Open `.folderpack` specification and contributor workflow.
- [`docs/performance-audit.md`](docs/performance-audit.md): Baseline and final benchmark methodology, measurements, and known runtime limits.
- [`docs/third-party-assets.md`](docs/third-party-assets.md): Third-party artwork, licensing audit, and community attributions.

---

## Technical Architecture

```
FolderPainter/
├── .github/workflows/ci.yml          # Windows CI (builds, tests, Clippy, rustfmt)
├── docs/                             # Audit report, library architecture, CLI/Nilesoft guide, asset provenance
│   ├── engineering-audit.md          # Phase 0 baseline codebase audit report
│   ├── installation-and-updates.md   # NSIS/MSI, WebView2, SmartScreen & Minisign guide
│   ├── performance-audit.md          # Baseline & final measurements and optimization notes
│   ├── privacy-and-network.md        # Offline-first guarantees and network surface
│   ├── troubleshooting.md            # Explorer refresh, Win11 menu, updater & conflict help
│   ├── cli-and-shell-integration.md  # Public CLI flags, JSON output, Win11 Explorer limits, Nilesoft examples
│   ├── icon-pack-format.md           # .folderpack v1.0 container, manifest schema, security limits, catalog JSON
│   ├── creating-icon-packs.md        # Contributor guide, licensing rules, CLI validation, moderation checklist
│   └── examples/                     # Validated developer-essentials.folderpack and community catalog example
├── src/                              # Frontend (React 19 + TypeScript + Tailwind v4)
│   ├── assets/                       # Optimized logo-128.png (13 KB) and clean-room preset PNG thumbnails
│   ├── components/                   # MyLibraryTab, PackModals, SettingsModal, IconLibraryTab, ColorWheel, IconDesignerTab, ContextMenuModal
│   ├── hooks/                        # useFolderIcon, useTheme (light/dark/system), useUpdater
│   └── lib/                          # i18n (en/zh-CN), designerPresets, types, Tauri 2 IPC wrappers
└── src-tauri/                        # Backend (Rust + Tauri 2 + SQLite v4 + Win32 Shell/DirectWrite API)
    ├── shell-ext/                    # Windows 11 IExplorerCommand COM shell extension DLL
    ├── scripts/                      # Context menu staging and Sparse MSIX packaging script
    ├── tests/                        # Phase 2-5 Windows integration tests + opt-in perf_benchmark
    └── src/
        ├── bin/folderpainter_cli.rs  # Dedicated console-subsystem automation CLI binary (`folderpainter-cli.exe`)
        ├── cli.rs                    # Public CLI, contributor pack validation/export, & Explorer verb dispatch
        ├── storage/                  # AppPaths separation + WAL SQLite v4 schema (`design_json`, `installed_packs`, `library`, `operations`)
        ├── shell/                    # Hardened desktop.ini INI engine, Win32 attributes, SHChangeNotify
        └── commands/                 # Async Tauri IPC handlers (library, system_fonts, context_menu, undo, ...)
```

---

## Getting Started

### Prerequisites

- **Windows:** Windows 10 (Build 19041+) or Windows 11 (x64)
- **Node.js:** v20+ recommended
- **Rust Toolchain:** Stable MSVC toolchain (`rustup default stable`)
- **Visual Studio Build Tools:** Desktop C++ / Windows SDK (10.0.19041+)

### Development & Testing

```powershell
# Install frontend dependencies
npm install

# Type-check, build frontend + shell extension bundle & run frontend tests
npx tsc --noEmit
npm run build:context-menu
npm run build
npm run test:frontend

# Run full Tauri development session
npm run tauri dev

# Run deterministic unit/integration suites & CI lints
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo fmt --manifest-path src-tauri/shell-ext/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo clippy --manifest-path src-tauri/shell-ext/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/shell-ext/Cargo.toml
```

---

## License

Distributed under the **MIT License**. See [`LICENSE`](LICENSE) for details. Third-party asset and provider provenance notes are documented in [`docs/third-party-assets.md`](docs/third-party-assets.md).
