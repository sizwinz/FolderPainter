# FolderPainter Privacy and Network Behavior

FolderPainter is built as a local-first Windows desktop utility with no user accounts, analytics, ad SDKs, crash telemetry, or proprietary cloud dependencies.

## 1. Local Data Stored on Disk

All application state lives locally under `%LOCALAPPDATA%\com.folderpainter.app\` (plus read-only discovery compatibility with legacy `%LOCALAPPDATA%\FolderPainter\`):

| Path | Purpose | Leaves Device? |
|---|---|---|
| `folderpainter.db` | SQLite WAL database (`user_version = 4`) storing operation history, My Library metadata, collections, `design_json`, packs, and preferences | Never |
| `library_assets\<sha24>.ico` | Content-addressed multi-resolution `.ico` files saved in My Library | Never (unless user explicitly runs Export Pack) |
| `cache\` and `cache\community_packs\` | Disposable cached metadata indexes (safely clearable in **Settings** without breaking customized folders) | Never |
| `context_menu\` | Local `menu.json`, preset/pinned `.ico` copies, and optional Sparse MSIX package stage read instantaneously by Explorer | Never |
| `backups\` | Pre-migration backups of legacy `history.json` files | Never |

Target folders customized with **Portable (`.folderpainter.ico`)** also store `.folderpainter.ico` alongside `desktop.ini` locally inside that folder.

## 2. Network Requests & Offline Lock Scoping

By default (`disable_all_online_providers = true`), FolderPainter blocks optional **Community Gallery**, **Iconify Online Sets**, and **Community Catalog Index** fetches during startup, designing, importing, and Explorer context menu enumeration (`Colors`, `Create`, `My Icons`, `8,088 Offline Icons`, and `Starter Packs` run 100% offline).

Four HTTPS capabilities exist:

1. **GitHub Releases Update Check (`tauri-plugin-updater`):**
   - Requests `https://github.com/sizwinz/FolderPainter/releases/latest/download/latest.json` over HTTPS and verifies update packages via the bundled Ed25519/Minisign public key.
   - Can be disabled on launch in **Settings -> Update Preferences -> Automatically check for updates on launch**.

2. **Optional Open-Source Online Icon Catalog (`Icons & Packs -> Online Sets`):**
   - Disabled out of the box (`Offline Lock`: `disable_all_online_providers = true`), while the **8,088 built-in Tabler/Lucide icons** work 100% offline.
   - Only fetches when the user explicitly toggles `Online Sets` on in **Icons & Packs** (or unchecks Offline Lock in Settings) and enters a search query.
   - Enforces a strict `DownloadPolicy` restricted exclusively to `https://api.iconify.design` across curated open-licensed collections (`mdi` Apache-2.0, `fluent` MIT, `ph` MIT, `ri` Apache-2.0, `bi` MIT, `tabler` MIT, `lucide` ISC), with private/loopback IP blocking and Rust SVG primitive sanitization (`parse_safe_svg_shapes`).

3. **Community Catalog Index (`Icons & Packs -> Starter Packs`):**
   - Disabled out of the box (`Offline Lock`).
   - Only fetches when the user explicitly unlocks optional online providers in Settings / Starter Packs and enters or browses an explicit static `community-catalog/v1` JSON URL (or selects a local `.json` index).
   - Enforces strict `DownloadPolicy` security controls in Rust: HTTPS-only for remote indexes and remote pack downloads (blocking local or UNC file paths inside remote JSON indexes), private/loopback/link-local IP rejection (SSRF defense), no unvalidated cross-origin redirects, download size caps, image dimension caps, timeouts, and mandatory SHA-256 verification before installing packs.
   - Automatic background pack downloads or silent auto-updates are never performed.

4. **Community Gallery (`https://raw.githubusercontent.com`, `https://api.github.com`):**
   - Disabled out of the box (`Offline Lock`: `disable_all_online_providers = true`) and enforced on both frontend and Rust backend commands.
   - Only fetches when the user explicitly opts in (via **Turn On Online Galleries** or **Settings -> Online & Providers**).
   - Fetches metadata and assets directly on demand from upstream public GitHub repositories (`icon11-community/Folder-Ico`, `sameerasw/folder-icons`, `dalps/minecraft11`) with 24-hour local cache, HTTPS-only `DownloadPolicy`, SSRF private-IP blocking, host/redirect allowlisting, `4 MB` payload limits, `2048px` decode caps, and `raw.githubusercontent.com`-only WebView CSP.
   - Saved icons from this source are registered with `is_verified = false` and flagged during pack export until explicit redistribution permissions are granted (see [third-party-artists.md](third-party-artists.md)). Legacy FolderIco APIs (`api.folderico.com`, `static.folderico.com`) have been removed completely.

## 3. Explorer Shell Extension (`folderpainter_shell_ext.dll`)

When Windows Explorer opens a folder context menu:
- The COM `IExplorerCommand` DLL executes **zero network requests**, **zero SQLite migrations**, and **zero image decoding**.
- It reads only the small validated local `context_menu\menu.json` manifest and references already-staged `.ico` paths.
