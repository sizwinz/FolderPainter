# Third-party artwork and credits

## Community Gallery

FolderPainter thanks the original creators. The gallery fetches these icons directly from their public GitHub sources after opt-in; the artwork is not bundled with the app. FolderPainter's MIT license does not apply to third-party artwork.

| Collection | Source and terms |
| --- | --- |
| Sameera’s Folder Icons | [Sameera Weerasinghe](https://sameerasw.com) · [sameerasw/folder-icons](https://github.com/sameerasw/folder-icons) · CC0-1.0 |
| Folder11 | [Folder11 contributors](https://github.com/icon11-community/Folder11) · [artwork source](https://github.com/icon11-community/Folder-Ico) · upstream personal-use terms; redistribution permission pending |
| Minecraft11 | [dalps/minecraft11](https://github.com/dalps/minecraft11) · upstream CC0-1.0; that does not grant rights to underlying Mojang artwork or trademarks. Unofficial fan artwork. |

Folder11 and Minecraft11 artwork is not exportable in FolderPainter packs. See [artist and source audit](third-party-artists.md) for additional attribution.

## Bundled symbols

FolderPainter includes Tabler (MIT), Lucide (ISC), and Feather-derived symbols (MIT). Read the [Tabler notice](../public/catalog/licenses/Tabler-LICENSE) and the [Lucide/Feather notices](../public/catalog/licenses/Lucide-LICENSE).

<details>
<summary>Historical asset and licensing audit</summary>

The version-specific entries below document older code paths and are not a description of the current app. See [privacy and internet access](privacy-and-network.md) for current network behavior.

## Bundled Artwork

| Asset Path / Source | Status Before v0.2.6 | Action Taken | Current License / Provenance |
|---|---|---|---|
| `src-tauri/assets/windows11_folders/*.{ico,png}` (13 pairs) | Byte-identical matches to proprietary Teorex FolderIco assets | Deleted all proprietary `.ico` and `.png` files from backend repository | Removed |
| `src-tauri/assets/windows_default_folder.png` and `src/assets/windows_default_folder.png` | Windows 11 system folder bitmap extraction | Replaced with clean-room 3D SDF/gradient artwork rendered in `src-tauri/src/commands/color_icons.rs` | MIT (Original FolderPainter project artwork) |
| `src/assets/windows11_folders/*.png` (13 thumbnails) | Duplicates of FolderIco folder extractions | Regenerated directly from clean-room MIT template via `tint_windows_folder` | MIT (Original FolderPainter project artwork) |
| `src/assets/logo-128.png`, `src/assets/logo.png`, `src-tauri/icons/*`, `src-tauri/nsis/*` | FolderPainter application branding derived from original logo artwork | Replaced UI bundle header reference (`966.77 KB`) with crisp `128x128` PNG (`12.97 KB`); gated `nsis_assets.rs` behind `#[cfg(test)]` | MIT (FolderPainter project branding) |
| Developer & UI vector badges (`lucide-react`) | ISC-licensed SVG icon components (`lucide-react`) | Retained; rendered locally in Icon Designer | ISC License |
| Emoji stickers & system fonts (`Segoe UI Emoji`, DirectWrite fonts) | Native Windows runtime font glyphs (`DirectWrite` enumeration) | Rendered locally via OS font stack and Windows DirectWrite API | System runtime font glyphs |

## External Community Contributions & Dependency Audit (Phase 5)

- **Community Attribution (`ElectroJam-Lab`, closed PR #1):**
  - Reused and validated Simplified Chinese (`zh-CN`) base translations in `src/lib/zh.ts` and Windows DirectWrite system font collection enumeration patterns in `src-tauri/src/commands/system_fonts.rs`.
  - Explicitly excluded PR #1's proprietary Apple SF Symbols dataset (`sfSymbols.ts`) because proprietary macOS symbol assets lack redistribution authorization for Windows open-source software.
- **Dependency Vulnerability Checks:**
  - Verified frontend production/dev dependency tree with `npm audit` (0 known vulnerabilities across all severities at Phase 5 verification time).

## External Service & API Endpoints

| Endpoint | Verification Result | Phase 1 Status |
|---|---|---|
| `api.folderico.com` / `static.folderico.com` | Commercial Teorex service; no binaries are redistributed in this MIT repo | Removed from all live code, commands, and Tauri CSP. Replaced with direct on-demand fetches from upstream public GitHub repositories (`icon11-community/Folder-Ico`, `sameerasw/folder-icons`, `dalps/minecraft11`); see [third-party-artists.md](third-party-artists.md). `FolderIcoLegacyProvider` stays disabled solely for unverified legacy discovery caches on disk. |
| `raw.githubusercontent.com` / `api.github.com` | Upstream public repositories for Community Gallery (`icon11-community/Folder-Ico` permission pending, `sameerasw/folder-icons` `CC0-1.0` approved 2026-12-16 with repo + `sameerasw.com` credit, `dalps/minecraft11` `CC0-1.0`) | Dynamically queried on demand exclusively inside `Icons & Packs -> Community Gallery` (`icon_library.rs`, gated by Offline Lock) with HTTPS, SSRF private-IP blocking, allowlisted hosts/redirects, size/dimension caps, `raw.githubusercontent.com`-only WebView CSP, creator credits underneath every collection, and zero third-party binaries bundled in this repo. |
| `github.com/sizwinz/FolderPainter/releases/latest/download/latest.json` | Official repository release endpoint for `tauri-plugin-updater` | Active when user or startup checks for signed updates over HTTPS with Ed25519/Minisign verification. |

## User-Owned Files on Disk

Existing `.ico` files stored inside `%LOCALAPPDATA%\FolderPainter\` (`icons/`, `custom_icons/`, `library_icons/`) created prior to v0.2.6 remain untouched on disk so previously customized Windows folders continue displaying their configured icons without breakage. New icons and SQLite state are stored under `%LOCALAPPDATA%\com.folderpainter.app\`.

## Phase 2 (v0.3.0) Asset Provenance & Migration Rules

- **Non-Destructive Discovery:** The v0.3.0 legacy discovery scanner inspects existing user-generated and imported `.ico` files across prior storage locations and registers valid `.ico` assets in My Library while keeping `is_legacy_preserved = 1` and preserving exact original file paths (`file_path`) so existing `desktop.ini` entries keep working.
- **Unverified Legacy Remote Cache Separation:** Any `.ico` files previously downloaded into legacy `%LOCALAPPDATA%\FolderPainter\library_icons\` remain mapped to the disabled `folderico-catalog` provider with `license_verified = false` and explicit attribution noting that redistribution rights are unverified. They are never re-licensed as open-source artwork.
- **Pluggable Provider Governance:** New `IconCatalogProvider` abstractions enforce explicit license metadata per provider (`User-Owned` for local library, `MIT` for FolderPainter clean-room procedural presets, explicit verification gate for external URLs) and default `disable_all_online_providers = true` so core workflows remain completely offline.
- **Added Rust Crate (`sha2 0.10.9`):** Dual-licensed MIT / Apache-2.0 (`RustCrypto/hashes`), used for SHA-256 content-addressing and duplicate detection in `src-tauri/src/storage/library.rs` and `src-tauri/src/commands/icon_import.rs`.

## Phase 4 (v0.4.0) Built-In Packs & Packaging Dependencies

- **Built-In Clean-Room Verified Packs (`src-tauri/src/commands/builtin_packs.rs`):**
  - Ships 3 built-in offline packs (`developer-essentials`, `creative-media`, `personal-workspace`, 6 icons each = 18 icons total) rendering FolderPainter's procedural clean-room 3D folder canvas (`MIT`) combined with generic 24x24 geometric symbol paths matching Lucide Icons (`v1.63.0`, ISC License, `Copyright (c) 2026 Lucide Icons and Contributors`) and Feather-derived shapes (MIT License, `Copyright (c) 2013-present Cole Bemis`).
  - Avoids proprietary or corporate trademark logos.
  - Embeds the verbatim dual `MIT` + `ISC` attribution notice (`BUILTIN_DUAL_LICENSE_TEXT`) inside every built-in `.folderpack`'s `LICENSE` file.
- **Added Rust Crate (`zip 9.9.0`):** MIT-licensed ZIP reader/writer (`zip-rs/zip2`) configured cleanly with pure-Rust `deflate-flate2-zlib-rs` (zero C system libraries or unused compression codecs) for `.folderpack` inspection, security validation, and export packaging in `src-tauri/src/commands/packs.rs`.

## 8,000+ Offline & Optional Online Open-Source Icon Catalog

- **Built-In 8,088 Offline Catalog (`public/catalog/offline-icons.json`, generated by `scripts/build-offline-catalog.mjs`):**
  - **Tabler Icons (`@iconify-json/tabler` v1.2.50, upstream v3.56.0, MIT License, Copyright (c) 2020-2026 Paweł Kuna):** `6,560` non-brand geometric vector icons composited live onto FolderPainter's clean-room 3D folder canvas (`MIT`). All `brand-*` corporate trademark icons were excluded.
  - **Lucide Icons (`@iconify-json/lucide` v1.2.165, ISC except for Feather-derived MIT icons, Copyright (c) 2026 Lucide Icons and Contributors and (c) 2013-present Cole Bemis):** `1,528` deduplicated non-overlapping vector icons (`8,088` offline icons total).
  - Pre-sanitized at build time into geometric SVG primitives only (`path`, `circle`, `rect`, `ellipse`, `line`, `polyline`, `polygon`), excluding scripts, foreign objects, external URLs, and event handlers.
  - Keep the original [Tabler MIT notice](../public/catalog/licenses/Tabler-LICENSE) and [Lucide ISC + Feather MIT notice](../public/catalog/licenses/Lucide-LICENSE) with any app or archive distributing these vectors. Source notices: [Tabler v3.56.0](https://github.com/tabler/tabler-icons/blob/v3.56.0/LICENSE) and [Lucide](https://github.com/lucide-icons/lucide/blob/4efd7845f98665cbc764c055fa90f3ac526ffc90/LICENSE).
- **Optional Open-Source Online Catalog (`src-tauri/src/commands/iconify.rs`):**
  - Strictly opt-in (`disable_all_online_providers` defaults to `true`, keeping the app 100% offline unless the user enables `Online Sets`).
  - Queries only `https://api.iconify.design` over HTTPS with private-IP blocking and restricted set prefixes (`mdi` Apache-2.0, `fluent` MIT, `ph` MIT, `ri` Apache-2.0, `bi` MIT, `tabler` MIT, `lucide` ISC), parsing responses through `parse_safe_svg_shapes` into validated geometric primitives with no raw SVG/HTML injection into the DOM and no relaxation of Tauri's strict CSP.

</details>
