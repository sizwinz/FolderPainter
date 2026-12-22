# Contributing to FolderPainter

Bug reports, translations, docs, and code are welcome. Start with the [issue tracker](https://github.com/sizwinz/FolderPainter/issues). For a bug, include the FolderPainter version, Windows version, installer or portable build, and steps to reproduce. Remove private folder paths from screenshots or logs.

## Build and test locally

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

The current desktop app lives in `native/` and shares core behavior with the CLI through `crates/folderpainter-core/`.

### Active vs Legacy Surface Boundary

- **Active UI (`native/`):** All new screens, workflows, accessibility fixes, and UX changes belong exclusively in `native/src/`.
- **Shared Core (`crates/folderpainter-core/`):** Storage, icon rendering, `.folderpack`, Explorer shell integration, updater verification, and Community Gallery clients.
- **Packaging & Shared Locales (`src-tauri/`, `src/lib/`):** Retained for NSIS/WiX/MSIX installer config, `folderpainter-cli`, and canonical locale dictionaries (`src/lib/zh.ts`, `src/lib/locales/*.ts`) enforced by `tests/frontend-regression.test.mjs`.
- **Archived Reference (`src/components/`, `src/App.tsx`):** Legacy v0.4.x React/Tauri frontend kept as a historical reference; do not implement new product features there.

- Use disposable folders and isolated profiles for tests. Do not write to a real library or the user's Explorer registration in automated checks.
- Preserve compatibility with existing SQLite profiles, `desktop.ini`, and Explorer integration. Use the [maintainer runbooks](docs/maintainers/README.md) for release and migration checks.
- Keep user-facing strings in sync with the locale dictionaries. Include [source and license details](docs/third-party-assets.md) for artwork, fonts, or other third-party material.
- In your pull request, explain what changed and list the checks you actually ran. Keep build output, private data, and signing credentials out of commits.
