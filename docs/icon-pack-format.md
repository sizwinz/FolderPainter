# FolderPainter Open Icon-Pack Format (`.folderpack` v1.0)

The `.folderpack` format is a documented, versioned, local-first archive specification for distributing Windows folder icon collections safely and deterministically without executable code, plugins, or proprietary runtime dependencies.

---

## 1. Archive Container Structure

A `.folderpack` file is a standard ZIP archive using `Stored` or `Deflated` compression. Every file inside the archive belongs to one of four explicitly permitted asset categories:

```text
developer-essentials.folderpack
├── manifest.json          # Required pack metadata, collection definitions, and SHA-256 icon index
├── LICENSE                # Recommended license and upstream attribution notice (UTF-8 text)
├── preview.png            # Optional pack preview image (PNG, max 2048x2048, max 4 MiB)
└── icons/                 # Required directory containing content-validated Windows .ico files
    ├── terminal.ico
    ├── source-code.ico
    └── database.ico
```

### Explicitly Prohibited Contents

- Executable code, scripts, shell files, libraries, shortcuts, or plugins (for example `.exe`, `.dll`, `.ps1`, `.bat`, `.cmd`, `.vbs`, `.js`, `.msi`, `.lnk`).
- Directory traversal paths (`..`), backslashes (`\`), leading slashes (`/`), Windows drive prefixes (`C:\`), UNC paths, NUL bytes, or duplicate archive entry paths differing only by case.
- ZIP symbolic links (`S_IFLNK`) or special Unix file types (FIFOs, device nodes, sockets).
- Any undeclared files outside `manifest.json`, UTF-8 license/README docs, declared PNG previews, and `icons/*.ico`.

---

## 2. Hard Security & Resource Limits

FolderPainter enforces bounded streaming decompression rather than trusting central directory headers:

| Guard | Maximum Limit |
| --- | --- |
| Archive `.folderpack` file size | `50 MiB` (`52,428,800` bytes) |
| Total ZIP entries | `512` entries |
| Total icon definitions | `250` icons |
| Cumulative uncompressed bytes across entire ZIP | `64 MiB` (`67,108,864` bytes) |
| Single `manifest.json` | `1 MiB` |
| Single `LICENSE` / `README.md` document | `256 KiB` |
| Single PNG preview (`preview.png` or `previews/*.png`) | `4 MiB`, max `2048x2048` pixels |
| Single `icons/*.ico` asset | `10 MiB`, valid ICO container header and frame DIB/PNG payloads |

Every extracted file is fully validated and hashed before FolderPainter creates or modifies any SQLite rows or durable `library_assets/` files. Cancellation or I/O failures roll back SQLite cleanly and delete uncommitted temporary files written during that attempt.

---

## 3. Manifest Schema (`format_version: "1.0"`)

`manifest.json` is UTF-8 JSON conforming to this structure:

```json
{
  "format_version": "1.0",
  "id": "developer-essentials",
  "name": "Developer Workspaces",
  "description": "Clean-room 3D folders tailored for codebases, terminals, databases, Git branches, APIs, and builds.",
  "version": "1.0.0",
  "author": {
    "name": "FolderPainter",
    "url": "https://github.com/sizwinz/FolderPainter",
    "email": null
  },
  "license": {
    "id": "MIT AND ISC",
    "text_file": "LICENSE",
    "attribution": "Folder Base: FolderPainter (MIT) | Symbol Geometry: Lucide/Feather (ISC/MIT)"
  },
  "homepage": "https://github.com/sizwinz/FolderPainter",
  "preview": "preview.png",
  "tags": ["developer", "code", "git", "database"],
  "collections": [
    {
      "id": "dev-essentials",
      "name": "Developer Workspaces",
      "description": "Organized development folder set."
    }
  ],
  "icons": [
    {
      "id": "terminal",
      "name": "Terminal & Scripts",
      "path": "icons/terminal.ico",
      "sha256": "<64-hex-sha256-of-ico-bytes>",
      "collection_ids": ["dev-essentials"],
      "tags": ["cli", "shell"],
      "license": "MIT AND ISC",
      "attribution": "3D Folder Base: FolderPainter (MIT); Glyph Path: Lucide/Feather (ISC/MIT)",
      "preview": null
    }
  ]
}
```

### Field Validation Rules

- **`format_version`**: Must currently equal `"1.0"`. Unsupported major versions are rejected cleanly.
- **`id` / `collections[].id` / `icons[].id`**: Lowercase slugs (`1..=64` chars, `[a-z0-9]`, followed by `[a-z0-9._-]`, no `..`), unique within their scope.
- **`author.url` & `homepage`**: Optional URLs; when set, only `http://` and `https://` schemes are permitted.
- **`license.id` & `license.attribution`**: Non-empty SPDX identifier (or explicit personal license statement) and required upstream credit string.
- **`icons[].path`**: Relative forward-slash ZIP path under `icons/` ending with `.ico`. Multiple logical icons may share the same deduplicated archive `.ico` path.
- **`icons[].sha256`**: Required 64-character lowercase hex SHA-256 digest of the exact `.ico` bytes stored at `icons[].path`. Mismatches abort pack validation immediately.

---

## 4. Asset Persistence & Lifecycle on Install

When a user installs a valid `.folderpack`:

1. Each unique `.ico` binary is stored content-addressed inside `%LOCALAPPDATA%\com.folderpainter.app\library_assets\<sha24>.ico` (`preserved_original_ico = 1`), retaining all embedded ICO resolution frames (`16x16`, `32x32`, `48x48`, `256x256`).
2. `installed_packs` records the installed pack version and linked `pack:<id>` provider entry; `pack_icons` maps `(pack_id, pack_icon_id)` to the user's `icons` record.
3. **Updates:** Existing favorites, Explorer menu pins, custom collections, usage history, and user-detached icons (`detached_by_user = 1`) are preserved.
4. **Hide / Disable / Uninstall:** Hiding or uninstalling a pack never deletes physical `.ico` binaries referenced by applied folders or undo history, ensuring desktop folder appearances remain intact.

---

## 5. Community Catalog Index Schema (`catalog_version: "1.0"`)

Static repositories and community mirrors serve a read-only UTF-8 JSON index (see [community-index.example.json](examples/community-index.example.json)):

```json
{
  "catalog_version": "1.0",
  "catalog_name": "Example Community Index",
  "updated_at": "2026-12-10",
  "packs": [
    {
      "id": "developer-essentials",
      "name": "Developer Workspaces",
      "description": "Clean-room 3D folders for developer directories.",
      "version": "1.0.0",
      "author_name": "FolderPainter Contributors",
      "author_url": "https://github.com/sizwinz/FolderPainter",
      "license_id": "MIT AND ISC",
      "attribution": "FolderPainter (MIT) & Lucide/Feather (ISC/MIT)",
      "homepage": "https://github.com/sizwinz/FolderPainter",
      "tags": ["developer", "code"],
      "icon_count": 6,
      "download_url": "https://example.org/packs/developer-essentials-1.0.0.folderpack",
      "preview_url": null,
      "sha256": "<64-hex-sha256-of-folderpack-archive>",
      "byte_size": 123456,
      "min_app_version": "0.4.0"
    }
  ]
}
```

### Trust Model vs Integrity

- `sha256` inside the community index guarantees **download integrity** (the downloaded `.folderpack` bytes match the index entry without corruption or transit tampering).
- A SHA-256 digest does **not** authenticate author identity on its own unless the index itself is hosted over trusted TLS (`https://`) from a reviewed repository or accompanied by verified release signatures.
- FolderPainter never auto-downloads or auto-installs community packs without explicit user action, and respects `disable_all_online_providers` by falling back cleanly to cached JSON snapshots or blocking remote network access.
