<div align="center">

<img src="docs/logo.png" alt="FolderPainter Logo" width="108" height="108" style="margin-bottom: 8px;" />

# FolderPainter

**The best free, open-source alternative to FolderIco.**  
Modern Windows folder customization studio. Transform directories into organized, color-coded, and beautifully themed workspaces with zero background overhead.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D6.svg)](https://microsoft.com/windows)
[![Tauri](https://img.shields.io/badge/Tauri-2.0-FFC131.svg)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-1.75%2B-DEA584.svg)](https://rust-lang.org)
[![React](https://img.shields.io/badge/React-19-61DAFB.svg)](https://react.dev)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.0%2B-3178C6.svg)](https://typescriptlang.org)
[![Tailwind CSS](https://img.shields.io/badge/Tailwind%20CSS-4.0-38B2AC.svg)](https://tailwindcss.com)

<br />

<img src="docs/screenshot.png" alt="FolderPainter Desktop Application" width="100%" style="border-radius: 12px; box-shadow: 0 8px 30px rgba(0,0,0,0.12);" />

</div>

---

## Overview

**FolderPainter** is the premier free, open-source alternative to FolderIco and other proprietary folder customization utilities. Built from the ground up on **Tauri 2** and **Rust**, it delivers native Windows Shell integration (`SetFileAttributesW`, `SHChangeNotify`, and atomic `desktop.ini` configuration) with 100% free MIT licensing, zero telemetry, and zero resident background services.

### Why FolderPainter over FolderIco?

| Dimension | FolderIco | FolderPainter |
|---|---|---|
| **License** | Proprietary / Paid license required | **100% Free & Open Source (MIT)** |
| **System Footprint** | Background tray process and services | **Zero background processes (runs only on demand)** |
| **Telemetry & Privacy** | Proprietary binary, phone-home activation | **Completely offline, 0 tracking or telemetry** |
| **Shell Integration** | Shell extension injection | **Native Win32 Shell API and desktop.ini standards** |
| **Color Customization** | Fixed color presets | **Procedural HSL studio with infinite bespoke shades** |
| **Catalog Depth** | Limited bundled icons | **5,000+ curated icons across 114 collections** |
| **Performance** | Legacy C++ / MFC architecture | **Tauri 2 + Rust + React 19 high-performance stack** |

---

## Key Features

### 1. Curated Icon Catalog (114 Collections)
- **5,000+ High-Fidelity Icons:** Curated collections including Funny Cats, Everyday, 3D Graphics, System Tools, Developer Stacks, and Multimedia.
- **Instant Search & Filtering:** Filter by collection author or query tags with real-time debounced search.
- **Two-Tier Asset Caching:** High-speed IndexedDB and local file caching with infinite scroll loading.
- **Safe Cache Management:** Purge cache anytime with modal confirmation and keyboard dismissal.

### 2. Interactive Icon Design Studio (FolderIco Studio Parity)
- **Folder Flap Masking:** Upload any photo, texture, or brand graphic and mask it precisely onto the front flap of the Windows 11 folder (`x: 20..236, y: 82..222, rx: 16`), preserving the 3D back plate, top tab, and interior documents.
- **Interactive Canvas Transformations:** Direct pointer manipulation on the 256x256 SVG canvas with 4 corner resize handles (`nw`, `ne`, `se`, `sw`) and center drag to pan in real time at 60 FPS.
- **Floating Quick-Action Bar:** Instant fit mode switching (`Cover` fill flap, `Contain` fit inside, `Custom`) and layer removal.
- **Full Emoji & Sticker Catalog:** Over 500 color emojis across 7 categories (Smileys, People, Animals, Food, Activities, Objects, Symbols) powered by native Windows Segoe UI Emoji, alongside developer vector icons with badge tinting.
- **Multi-Resolution Native `.ico` Engine:** Mathematical alpha blending and Lanczos3 resampling in Rust compiling genuine Windows multi-res `.ico` binaries (16 to 256px).

### 3. Procedural Color & HSL Studio
- **12 Windows Explorer Presets:** Calibrated shades (Cobalt Blue, Emerald Green, Crimson Red, Sunflower Yellow, Violet, Slate) optimized for high contrast against Explorer backgrounds.
- **Dynamic HSL Wheel:** Procedural color generator rendering bespoke folder icons for any Hue, Saturation, and Lightness combination.
- **Custom Image Converter:** Convert arbitrary PNG, JPG, JPEG, WebP, or BMP images into multi-resolution `.ico` binaries preserving transparency and aspect ratios.

### 4. Tree Recursion, Shell Maintenance & Selective Undo
- **Apply to All Subfolders:** Toggle recursive processing to update entire directory trees in a single atomic action.
- **Target Folder Icon Inspection:** Automatically inspects and previews the existing icon of any selected folder before modifications.
- **Visual Undo & Redo History:** View visual history cards with before/after thumbnails, timestamps, and target paths.
- **Specific Undo Targeting:** Revert any specific folder mutation from history without rolling back subsequent actions.
- **Windows Icon Cache Repair:** Built-in repair utility to purge corrupted `IconCache.db` and Explorer thumbnail databases, issuing a shell-wide `SHCNE_ASSOCCHANGED` broadcast to force instant icon repaints.
- **Atomic Desktop.ini Merging:** Preserves existing folder metadata (`[ViewState]`, localized folder names) while editing only the `[.ShellClassInfo]` section.

### 5. Modern UI & Performance
- **Executive Dark & Light Theming:** Native Windows DWM titlebar synchronization with custom 6px translucent floating scrollbars.
- **1:1 Authentic Windows 11 Previews:** Live preview card and color presets use the authentic Windows 11 default folder icon and color assets matching FolderIco.
- **Cryptographic Auto-Updater & Restart:** Automatic background update check on startup with seamless one-click update & restart, verified via Ed25519/Minisign signatures.

---

## Technical Architecture

FolderPainter pairs a React 19 frontend with a Rust backend connected via Tauri 2 IPC channels:

```
FolderPainter/
├── docs/                             # Documentation assets and screenshots
│   └── screenshot.png
├── src/                              # Frontend (React 19 + TypeScript + Tailwind v4)
│   ├── assets/                       # Branding logos and vector graphics
│   ├── components/                   # Modular UI components
│   │   ├── CachedIconImage.tsx       # IndexedDB and HTTP image cache renderer
│   │   ├── ColorWheel.tsx            # Interactive procedural HSL color picker
│   │   ├── CustomIconTab.tsx         # Drag-and-drop image-to-ICO converter
│   │   ├── IconDesignerTab.tsx       # Interactive icon studio with cover masking & emoji stickers
│   │   ├── IconGrid.tsx              # Authentic 3D folder rendering component
│   │   └── IconLibraryTab.tsx        # Infinite-scrolling catalog browser
│   ├── hooks/                        # Custom React state machines
│   │   ├── useFolderIcon.ts          # Core icon assignment & undo/redo logic
│   │   ├── useTheme.ts               # Theme synchronizer (Light/Dark/System)
│   │   └── useUpdater.ts             # Cryptographic auto-update lifecycle
│   ├── lib/                          # Type definitions and Tauri IPC invoke wrappers
│   └── styles.css                    # Tailwind CSS v4 styling and custom scrollbar definitions
├── src-tauri/                        # Backend (Rust + Win32 Shell API)
│   ├── src/
│   │   ├── commands/                 # Tauri IPC command controllers
│   │   │   ├── color_icons.rs        # Procedural HSL generator and multi-res ICO builder
│   │   │   ├── folder_icon.rs        # Directory traversal & icon assignment
│   │   │   ├── icon_convert.rs       # Image rasterization to ICO format
│   │   │   ├── icon_designer.rs      # Native multi-res compositor for custom covers & stickers
│   │   │   ├── icon_library.rs       # Local catalog indexer & download cache
│   │   │   ├── icon_repair.rs        # Windows Explorer shell cache repair
│   │   │   ├── undo.rs               # Persistent undo/redo state manager
│   │   │   └── window_theme.rs       # Windows DWM titlebar dark mode bridge
│   │   ├── shell/                    # Win32 FFI and filesystem operations
│   │   │   ├── attributes.rs         # Win32 SetFileAttributesW (System / ReadOnly)
│   │   │   ├── desktop_ini.rs        # INI parser and [.ShellClassInfo] writer
│   │   │   └── notify.rs             # Win32 SHChangeNotify shell broadcasting
│   │   └── lib.rs                    # Application entry point and plugin registration
│   ├── nsis/                         # Custom branded NSIS installer headers and banners
│   └── tauri.conf.json               # Tauri 2 configuration manifest
```

---

## Win32 Shell Protocol

Windows Explorer renders custom folder glyphs based on a four-stage shell protocol:

| Step | Mechanism | Implementation |
|---|---|---|
| **1. Configuration** | `desktop.ini` creation | Writes `[.ShellClassInfo] IconResource=path\to\icon.ico,0` |
| **2. Hidden Attributes** | File security flags | Sets `FILE_ATTRIBUTE_HIDDEN` and `FILE_ATTRIBUTE_SYSTEM` on `desktop.ini` |
| **3. Directory Attribute** | Folder dispatch flags | Assigns `FILE_ATTRIBUTE_SYSTEM` on the target directory (`SetFileAttributesW`) |
| **4. Shell Invalidation** | Explorer cache refresh | Broadcasts `SHCNE_UPDATEITEM`, `SHCNE_UPDATEDIR`, and `SHCNE_ASSOCCHANGED` |

---

## Getting Started

### Prerequisites

- **Windows:** Windows 10 (Build 19041+) or Windows 11 (x64 / ARM64)
- **Node.js:** v18.0.0 or higher
- **Rust Toolchain:** v1.75.0 or higher (`rustup default stable`)
- **Visual Studio Build Tools:** C++ build tools workload (for MSVC linking)

### Installation & Development

On Windows, double-click [`Start-Dev.cmd`](Start-Dev.cmd) to start the desktop app with hot reload. The launcher installs missing JavaScript dependencies and uses the project-local Rust toolchain when available. It stores the development profile and icon history under `src-tauri/target/dev-data`.

```powershell
# Clone the repository
git clone https://github.com/sizwinz/FolderPainter.git
cd FolderPainter

# Install frontend dependencies
npm install

# Run in development mode with hot reload
npm run tauri dev
```

### Local SF Symbols badge library

In **Icon Designer → Stickers & emoji → Badges → SF Symbols**, the local pack provides monochrome vector previews, category filtering, and offline search. Canonical symbol names and English keywords are indexed, along with Chinese category names and common Chinese search terms.

The generated pack lives in `public/sf-symbols.local` and is kept local to this checkout. Vite includes it in builds from this checkout. The [pinned vector exports](https://github.com/brendanballon/sfsymbols-svg/tree/97cfe9934f0795e8d179bf88b966ad759afbc0b0) identify the 6,404 symbols in the catalog and provide a fallback. Category and search metadata come from the [Apple SF Symbols installer](https://developer.apple.com/sf-symbols/).

The Thin, Regular, and Bold options use the named instances in Apple's `SF-Pro.ttf` included with SF Symbols 7.2. The generator uses [symbol names and characters copied from SF Symbols 7.2](https://github.com/MoOx/sf-symbols-svg/tree/6204766fe6ae44c2a71cea9923ff9da3ba8be96b/sources/7.2) to look up the glyphs. The original font stays outside the app. The picker loads the extra outlines from the local pack when you select a symbol.

Install Python and `fonttools>=4.69` to regenerate the pack.

```powershell
py -3 scripts/build_sf_symbols.py --contents "C:\path\SF Symbols.app\Contents" `
  --svg-archive "C:\path\outline-archive.zip" --version 7.2 `
  --weight-font "C:\path\SF-Pro.ttf" --weight-names "C:\path\names.txt" `
  --weight-characters "C:\path\symbols.txt"
```

### Building Release Installers

To compile optimized release binaries with NSIS installer generation:

```powershell
npm run tauri build
```

Compiled deliverables will be located in:
- **NSIS Installer:** `src-tauri/target/release/bundle/nsis/FolderPainter_0.1.0_x64-setup.exe`
- **Standalone Binary:** `src-tauri/target/release/FolderPainter.exe`

---

## Testing & Quality Assurance

FolderPainter includes automated unit test suites covering the Win32 shell integration, INI parsing, procedural ICO encoders, and undo history stacks:

```powershell
# Run backend test suite
cd src-tauri
cargo test

# Run frontend TypeScript and bundle checks
cd ..
npm run build
```

To run the visual desktop regression, use a Visual Studio Developer PowerShell on an interactive Windows desktop with thumbnails enabled. The test creates three temporary desktop folders, applies distinct icons, and compares the actual desktop pixels. It also checks the Repair Icons button. Only the test icons' cropped screenshots are saved in `test-results`.

```powershell
cl /nologo /EHsc e2e\windows-desktop-pixels.cpp /Fo"$env:TEMP\folderpainter-desktop-pixels.obj" /Fe"$env:TEMP\folderpainter-desktop-pixels.exe" /link Ole32.lib OleAut32.lib Shell32.lib Shlwapi.lib User32.lib Gdi32.lib Uuid.lib
$env:FOLDERPAINTER_DESKTOP_PIXEL_PROBE = "$env:TEMP\folderpainter-desktop-pixels.exe"
npm run test:e2e -- --grep 'real desktop pixels'
```

---

## Contributing

Contributions, bug reports, and suggestions are welcome. Please open an issue or pull request on GitHub.

1. Fork the Project
2. Create your Feature Branch (`git checkout -b feature/AmazingFeature`)
3. Commit your Changes (`git commit -m "feat: add AmazingFeature"`)
4. Push to the Branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request

---

## License

Distributed under the **MIT License**. See [`LICENSE`](LICENSE) for more information.
