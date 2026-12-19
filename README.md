<div align="center">

<img src="docs/logo.png" alt="FolderPainter logo" width="108" />

# FolderPainter

**Give your folders a little more personality.**

A fast, offline-first native **Rust / [GPUI](https://gpui.rs/)** Windows app for coloring folders, designing layered icons, organizing collections, and customizing Windows Explorer right-click menus.

[![Download FolderPainter](https://img.shields.io/badge/Download-v0.5.0%20Windows-2563eb?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/sizwinz/FolderPainter/releases/latest)

[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%26%2011%20(x64)-0078D6)](docs/installation-and-updates.md)
[![Built with Rust and GPUI](https://img.shields.io/badge/Built%20with-Rust%20%26%20GPUI-12664e)](https://gpui.rs/)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

[Features](#features) · [Download](#download) · [Screenshots](#screenshots) · [Portable Mode](#portable-mode) · [Shortcuts](#keyboard-shortcuts) · [Privacy](#privacy-and-network) · [Documentation](#documentation) · [Development](#development)

https://github.com/user-attachments/assets/4a5b2ad9-25da-46f9-8a47-46139969a74a

</div>

## Overview

FolderPainter is a free, open-source desktop app for customizing folder icons on 64-bit Windows 10 and Windows 11. Starting with **v0.5.0**, FolderPainter runs as a native Rust / GPUI application with no bundled WebView runtime, keeping startup fast and keeping your library, colors, designer, and 8,088 offline symbols available without an internet connection.

Existing `v0.4.x` libraries, saved designs, collections, history, icon packs, and Windows Explorer registrations stay compatible.

## Features

- **Colors:** Pick from 11 preset colors, enter a custom HEX code, or tune hue, saturation, and lightness with live sliders. Compare **Before** and **Preview**, or test with **Try on sample** before touching any real folder.
- **Layered Icon Designer (`Create`):** Combine a tinted base folder, photo cover (`fill` or `contain`), emoji or image stickers, and text labels. Drag directly on the canvas to move, resize, or rotate layers, enter exact numeric values, toggle layer visibility, and save or re-edit designs later.
- **My Icons Library:** Browse saved and imported icons in a responsive bordered card grid (24 per page). Highlight favorites with a golden star, filter by All, Favorites, Recent, or custom collections, and use **Organize...** mode with directly clickable checkboxes, full-card selection, **Select page**, **Select all** (up to 250 icons), and **Clear**. Import single files (`ICO`, `PNG`, `JPEG`, `BMP`, `WebP`), entire folders/trees, or `.folderpack` archives.
- **Community Gallery (`Icons & Packs -> Community`):** Fetch icons directly from GitHub on demand with per-source opt-in consent and zero bundled third-party binaries:
  - **Sameera's Folder Icons** (`sameerasw/folder-icons`, `CC0-1.0`, 70 reviewed icons with category filters and **Save Offline...**)
  - **Folder11** (`icon11-community/Folder11` & `Folder-Ico`, 1,720 icons, non-exportable)
  - **Minecraft11** (`dalps/minecraft11`, `CC0-1.0`, unofficial fan pack, 53 icons, non-exportable)
- **8,088 Offline Symbols & Starter Artwork:** Search sanitized MIT/ISC symbols from **Tabler Icons** and **Lucide / Feather** by category with **White / Dark** ink switching and instant folder previews, plus 18 ready-to-use finished folder icons under **Starter & Pack Artwork**.
- **Built-in Credits with Clickable Links:** Review offline licenses and Community Gallery attribution, licensing status, and clickable upstream repository links under **Icons & Packs -> Credits**.
- **Safe Painting, Undo & History:** Preview before applying changes, select multiple folders or drag and drop them into the app, keep **Restore Default** separate from **Undo**, and inspect every operation in **History** (with interrupted-operation safety checks).
- **Windows Explorer Integration:** Adds a Classic right-click submenu with `Position = "Top"` (`Directory\shell\FolderPainter` and `Directory\Background\shell\FolderPainter`) featuring pinned icons, presets, restore, import, and open actions. Check status and run **Repair / Refresh...** directly inside **Settings -> Windows Explorer**.
- **Themes, Languages & Accessibility:** Switch between **System**, **Light**, and **Dark** themes, enable **High-contrast focus**, and pick from 10 languages via a floating dropdown menu: English, Simplified Chinese, Traditional Chinese, Japanese, Korean, Spanish, French, German, Portuguese (Brazil), and Russian.

## Download

1. Open the [latest release (`v0.5.0`)](https://github.com/sizwinz/FolderPainter/releases/latest).
2. Choose the package that fits your setup:
   - **NSIS Installer:** `FolderPainter_0.5.0_x64-setup.exe` (recommended for most users)
   - **MSI Installers:** `FolderPainter_0.5.0_x64_en-US.msi` or `FolderPainter_0.5.0_x64_zh-CN.msi`
   - **Portable Archive:** `FolderPainter_0.5.0_x64-portable.zip` (extract and run `FolderPainter.exe`)
   - **Verification & Updates:** `SHA256SUMS.txt` and signed updater manifest `latest.json` (plus `.sig` files for each package)
3. Open FolderPainter, click **Choose Folder** (or drag and drop folders), pick a color or icon, and apply.

**System requirements:** 64-bit Windows 10 (version 2004 or newer) or Windows 11.

> **Upgrading from `v0.4.x`:** Back up `%LocalAppData%\com.folderpainter.app` before upgrading. If the NSIS installer shows **Uninstall before installing**, leave **Delete application data** unchecked so your saved icons, collections, and history are preserved.

Windows SmartScreen may display a warning because the installer is not Authenticode-signed. See the [installation and updates guide](docs/installation-and-updates.md) for checksum verification and manual update checks (`Settings -> About -> Check for updates`).

### Windows 11 Context Menu Notes

- The installer registers the Classic Explorer submenu (shown under **Show more options** on Windows 11). If you upgraded from an older Classic menu layout, open **Settings -> Windows Explorer**, click **Check Explorer status**, and run **Repair / Refresh...** to apply `Position = "Top"`.
- The top-level Windows 11 Modern context menu uses the staged sparse MSIX package (`context_menu_bundle\FolderPainterShell.msix`), which requires Developer Mode (for local testing) or an Authenticode-signed package for public distribution. With Developer Mode enabled, you can register it for testing via PowerShell:

```powershell
Add-AppxPackage -Path "$env:LocalAppData\FolderPainter\context_menu_bundle\FolderPainterShell.msix" -ExternalLocation "$env:LocalAppData\FolderPainter" -ErrorAction Stop
```

## Portable Mode

1. Download and extract `FolderPainter_0.5.0_x64-portable.zip` to any writable folder (do not launch directly from inside the zip viewer).
2. Run `FolderPainter.exe`.

Portable builds store configuration, SQLite database, cache, and history inside `.\data\` next to `portable.ini`, leaving `%LocalAppData%\com.folderpainter.app` untouched. Classic Explorer menu auto-registration is skipped in portable mode.

## Screenshots

[![FolderPainter v0.5.0 Colors workspace with presets, custom HEX input, HSL sliders, and dark preview canvas](docs/screenshot.png)](docs/screenshot.png)

| Layered icon designer (`Create`) | My Icons library grid (`My Icons`) |
| --- | --- |
| [![FolderPainter layered icon designer with photo cover, sticker, label, and transform sliders](docs/screenshots/designer.png)](docs/screenshots/designer.png) | [![FolderPainter My Icons grid with golden favorite star, collections, and organize toolbar](docs/screenshots/my-icons.png)](docs/screenshots/my-icons.png) |
| **Community: Sameera's Folder Icons** | **8,088 offline symbols (`Symbols`)** |
| [![FolderPainter Community Gallery showing Sameera's 70 reviewed folder icons with offline pack controls](docs/screenshots/gallery.png)](docs/screenshots/gallery.png) | [![FolderPainter offline symbols browser showing 8,088 MIT and ISC icons with amber folder preview](docs/screenshots/offline-icons.png)](docs/screenshots/offline-icons.png) |
| **Community: Folder11 (1,720 icons)** | **Community: Minecraft11 (53 icons)** |
| [![FolderPainter Community Gallery showing Folder11 icons with preview, Save, and Original actions](docs/screenshots/community-folder11.png)](docs/screenshots/community-folder11.png) | [![FolderPainter Community Gallery showing Minecraft11 icons with Observer preview](docs/screenshots/community-minecraft11.png)](docs/screenshots/community-minecraft11.png) |

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+O` | Choose destination folder |
| `Ctrl+Enter` | Review and paint selected folder(s) |
| `Ctrl+H` | Open History |
| `Ctrl+1` - `Ctrl+5` | Switch between Colors, Create, My Icons, Icons & Packs, and Community |
| `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) | Undo / Redo (layer edit in `Create`, folder history elsewhere) |
| `Ctrl+,` | Open Settings |
| `Tab` / `Shift+Tab` | Move focus forward / backward |
| `Escape` | Close open menus, dialogs, or placement edit mode |

## Privacy and Network

- **Local by default:** Your saved icons, collections, history, colors, icon designer, 18 starter folder designs, and 8,088 bundled Tabler/Lucide symbols all work completely offline with no telemetry.
- **Explicit network access only:**
  - **Community Gallery:** Disabled until you explicitly opt in per source. Assets are fetched directly from `raw.githubusercontent.com` / `api.github.com` at pinned revisions with Git blob verification.
  - **Update checks:** Triggered only when you click **Check for updates** in **Settings -> About** (blocked automatically when Offline Lock is enabled).
- **Third-party icon terms:** `Tabler Icons` (MIT) and `Lucide / Feather` (ISC) are bundled offline. `Sameera's Folder Icons` (`CC0-1.0`, email approval `2026-12-16`), `Folder11` (no formal license; personal-use upstream README; permission pending), and `Minecraft11` (`CC0-1.0`; unofficial fan pack with Mojang textures disclaimer) are not bundled inside FolderPainter. `Folder11` and `Minecraft11` icons are blocked from `.folderpack` exports.

Read more in [privacy and network](docs/privacy-and-network.md), [third-party assets](docs/third-party-assets.md), and [third-party artists](docs/third-party-artists.md).

## Documentation

- [Installation and updates](docs/installation-and-updates.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Command-line and Explorer integration](docs/cli-and-shell-integration.md)
- [Create and share icon packs](docs/creating-icon-packs.md) · [Icon pack format](docs/icon-pack-format.md)
- [Library architecture](docs/library-architecture.md) · [Native release gates](docs/native-release-gates.md)
- [Third-party assets and licenses](docs/third-party-assets.md) · [Third-party artists audit](docs/third-party-artists.md)

## Development

FolderPainter is organized as a Cargo workspace:

- `crates/folderpainter-core`: Shared storage, SQLite library, folder icon engine, `.folderpack` handling, Explorer registry/MSIX logic, Community Gallery client, and minisign updater verifier.
- `native`: Native Rust / GPUI desktop app (`FolderPainter-GPUI`).
- `src-tauri/shell-ext`: Windows 11 `IExplorerCommand` COM shell extension DLL.
- `src-tauri` & `src`: Legacy CLI binary (`folderpainter-cli`), NSIS/WiX packaging configuration, canonical locale dictionaries (`src/lib/zh.ts`, `src/lib/locales/*.ts`), and legacy Tauri reference frontend.

### Prerequisites (Windows)

- Rust MSVC toolchain `1.100.1-x86_64-pc-windows-msvc` (required for `gpui-macros 0.3.0`)
- Visual Studio C++ Build Tools with the Windows SDK
- Node.js 22 (for contract/locale checks and Tauri NSIS/WiX bundler CLI)
- Python 3.11+ (for packaging and Windows smoke verification scripts)

### Common Commands

```powershell
# Run the native GPUI app (with Explorer controls and all 3 Community sources)
cargo +1.100.1-x86_64-pc-windows-msvc run --locked -p folderpainter-native --features installed-shell,personal-community-testing

# Formatting and lints
cargo +1.100.1-x86_64-pc-windows-msvc fmt --manifest-path Cargo.toml -- --check
cargo +1.100.1-x86_64-pc-windows-msvc clippy --locked -p folderpainter-native --features installed-shell,personal-community-testing --all-targets -- -D warnings

# Core, native, and shell extension tests
cargo +1.100.1-x86_64-pc-windows-msvc test --locked -p folderpainter-native --features installed-shell,personal-community-testing
cargo +1.100.1-x86_64-pc-windows-msvc test -p folderpainter-core --locked --features bundled-catalog,personal-community-testing --lib
cargo +1.100.1-x86_64-pc-windows-msvc test --manifest-path src-tauri/shell-ext/Cargo.toml --locked

# Contract, locale parity, and packaging checks
node --test tests/packaging-contract.test.mjs tests/frontend-regression.test.mjs tests/release-version.test.mjs
python -B scripts/test_verify_native_installer.py -v
python -B native/tests/test_windows_smoke.py -v
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines.

## Contributing

Found a bug or have an idea? [Open an issue](https://github.com/sizwinz/FolderPainter/issues) or submit a pull request. Documentation, translations, and code contributions are welcome.

## License

FolderPainter is licensed under the [MIT License](LICENSE). See [third-party assets and licenses](docs/third-party-assets.md) for attribution and upstream provider details.
