<div align="center">

<img src="docs/logo.png" alt="FolderPainter logo" width="108" />

# FolderPainter

**Give your folders a little more personality.**

Choose a color, make your own icon, or find the perfect one for every folder.

[![Download FolderPainter](https://img.shields.io/badge/Download-Windows-2563eb?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/sizwinz/FolderPainter/releases/latest)

[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%26%2011-0078D6)](docs/installation-and-updates.md)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)

[Features](#features) · [Download](#download) · [Screenshots](#screenshots) · [Documentation](#documentation) · [Contributing](#contributing)

https://github.com/user-attachments/assets/4a5b2ad9-25da-46f9-8a47-46139969a74a

</div>

## Make your folders feel like yours

FolderPainter is a free, open-source Windows app for customizing folder icons. Give projects their own colors, keep your favorite designs together, and find the right folder at a glance.

## Features

- **Pick any color.** Start with a preset or mix your own shade.
- **Create something personal.** Add stickers, photos, and text in the icon designer.
- **Find more icons.** Explore the Community Gallery, browse over 8,000 built-in offline icons, or import your own images and icons.
- **Keep your favorites close.** Save icons to My Icons, organize them into collections, and pin favorites to the Explorer menu.
- **Work your way.** Paint folders from the app or the Explorer right-click menu, and use undo and redo when you change your mind.
- **Make it comfortable.** Choose a light, dark, or system theme in 10 languages: English, Simplified and Traditional Chinese, Japanese, Korean, Spanish, French, German, Portuguese (Brazil), and Russian.

## Download

1. Open the [latest release](https://github.com/sizwinz/FolderPainter/releases/latest).
2. Download the Windows setup file ending in `-setup.exe` and run it, or extract the portable archive ending in `-portable.zip` to run `FolderPainter.exe` without installing.
3. Open FolderPainter, choose a folder, pick an icon, and click **Paint Folder**.

FolderPainter supports **64-bit Windows 10 (version 2004 or newer) and Windows 11**. MSI installers are also available on the release page.

Windows may show a SmartScreen warning because the installer is not digitally signed. See the [installation guide](docs/installation-and-updates.md) for more information, including checksums and updates.

## Screenshots

| Create custom icons | Organize your icons |
| --- | --- |
| [![FolderPainter icon designer with a cat sticker](docs/screenshots/designer.png)](docs/screenshots/designer.png) | [![My Icons library with collections and saved icons](docs/screenshots/my-icons.png)](docs/screenshots/my-icons.png) |
| **Explore the Community Gallery** | **Browse offline icons** |
| [![FolderPainter community gallery showing folder icon collections](docs/screenshots/gallery.png)](docs/screenshots/gallery.png) | [![Offline folder icon catalog with color and category filters](docs/screenshots/offline-icons.png)](docs/screenshots/offline-icons.png) |

## GPUI redesign preview

FolderPainter's native Rust and [GPUI](https://gpui.rs/) redesign is in development on [`rewrite/gpui`](https://github.com/sizwinz/FolderPainter/tree/rewrite/gpui). **This is an unreleased preview, not a new installer or an update to the stable app.**

The sample folder takes center stage, with a Before/Preview toggle and the color or layer controls alongside it. **Try on sample** lets you experiment without changing a real folder.

| Color workspace | Layered icon designer |
| --- | --- |
| [![Blue sample folder on the dark preview canvas beside folder color presets and sliders](docs/screenshots/gpui/colors-dark.webp)](docs/screenshots/gpui/colors-dark.webp) | [![Orange sample folder with a QA label beside label, sticker, cover, and base layers](docs/screenshots/gpui/create-with-label.webp)](docs/screenshots/gpui/create-with-label.webp) |

### Try the Windows x64 preview

1. Sign in to GitHub and open [Native GPUI Windows](https://github.com/sizwinz/FolderPainter/actions/workflows/native-windows.yml?query=branch%3Arewrite%2Fgpui). Select a successful run for the `rewrite/gpui` commit you want. An older run may show the previous layout.
2. Under **Artifacts**, download `FolderPainter-GPUI-preview-x64` and extract it into a new folder. Run `FolderPainter-GPUI.exe` from there; no installer is included.
3. Start with **Try on sample**. To try painting, use a disposable folder: painting changes the selected Windows folder even in the preview.

The preview uses a separate library and history in `%LOCALAPPDATA%\com.folderpainter.app\gpui-preview`. To keep them by the executable instead, run `.\FolderPainter-GPUI.exe --portable` from PowerShell; the preview stores data in `data\gpui-preview`. Live Community Gallery browsing, Explorer menu registration, and automatic updates are not included in this preview.

## Your icons, your choice

Your saved icons and collections stay on your computer. The built-in colors, designer, and offline icon catalog work without an internet connection. The Community Gallery, optional online icon sets, and update checks use the internet. You can manage online options and update checks in Settings.

Read more in the [privacy and network guide](docs/privacy-and-network.md).

## Documentation

- [Installation and updates](docs/installation-and-updates.md)
- [Troubleshooting](docs/troubleshooting.md)
- [Command-line and Explorer integration](docs/cli-and-shell-integration.md)
- [Create and share icon packs](docs/creating-icon-packs.md) · [Icon pack format](docs/icon-pack-format.md)
- [Library architecture](docs/library-architecture.md) · [Third-party assets and licenses](docs/third-party-assets.md)

## Development

FolderPainter is built with Tauri, Rust, React, and TypeScript. To run it from source on Windows, install Node.js 22, the Rust MSVC toolchain, and the Visual Studio C++ build tools with the Windows SDK. CI uses Rust 1.97.1.

```powershell
npm ci
npm run tauri dev
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines and additional checks.

## Contributing

Found a bug or have an idea? [Open an issue](https://github.com/sizwinz/FolderPainter/issues) or send a pull request. Documentation, translations, and code contributions are welcome.

## License

FolderPainter is available under the [MIT License](LICENSE). See [third-party assets and licenses](docs/third-party-assets.md) for attribution and provider details.
