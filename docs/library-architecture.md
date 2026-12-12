# FolderPainter My Library & Asset Architecture (v0.3.0 to v0.4.x)

This document describes the persistence architecture, asset lifecycle guarantees, importer validation pipeline, provider abstraction, portable folder-icon mode, and migration design across Phases 2 through 5.

## 1. Unified SQLite Storage (Schema v4)

All icon library metadata, editable Studio designs, installed icon packs, and folder customization history live in the single transactional SQLite database (`%LOCALAPPDATA%\com.folderpainter.app\folderpainter.db`), configured in WAL mode with `busy_timeout = 5000ms` so the Tauri GUI, `folderpainter-cli.exe`, and headless context-menu CLI commands share consistent state.

When opening an already-migrated database (`PRAGMA user_version == 4`), `StorageStore::open` fast-paths past DDL execution and `Immediate` write transactions so CLI invocations and warm startups minimize SQLite lock acquisition.

### Core Library Tables (`user_version = 4`)

- **`providers`**: Registered icon sources (`id`, `name`, `kind`, `is_online`, `is_verified`, `enabled`, `hidden`, `license_name`, `attribution_text`). Seeds `local-library` (User-Owned), `builtin-presets` (MIT Clean-Room Studio), and disabled/unverified `folderico-catalog`.
- **`icon_assets`**: Deduplicated physical `.ico` asset registry keyed by SHA-256 hash (`id`, `sha256` UNIQUE, `file_path`, `byte_size`, `variant_count`, `max_dimension`, `preserved_original_ico`, `is_legacy_preserved`, `source_format`). Multiple logical icons and multiple collections can reference a single `icon_assets` row without duplicating binary `.ico` files on disk.
- **`icons`**: User-facing icon records (`id`, `asset_id`, `display_name`, `source_type`, `provider_id`, `source_sha256`, `attribution`, `is_favorite`, `pinned_order`, `preview_data_url`, `use_count`, `last_used_at`, and v4 additive `design_json TEXT` storing full editable Icon Designer state).
- **`collections` & `collection_memberships`**: Many-to-many organization of icons into ordered collections (`sort_order`) with optional descriptions. `query_library_icons` batch-loads memberships in 500-item SQLite chunks to eliminate N+1 query overhead on libraries with 1,000+ icons. Deleting a collection cascades only membership rows and never deletes icons or physical `.ico` files.
- **`installed_packs` & `pack_icons` (v3)**: Tracks imported `.folderpack` packages, provider state (`enabled`/`hidden`), and `detached_by_user` ownership.
- **`icon_usage`**: Usage audit trail populated only when `execute_batch_internal` finalizes an `apply` operation with status `"completed"`. Rolled-back, cancelled, or failed operations do not increment usage counts or Recent timestamps.
- **`operation_items` additive columns**: `original_portable_ico_existed` and `original_portable_ico_raw` preserve pre-operation `.folderpainter.ico` state cleanly for portable mode rollback, undo, and redo.
- **`app_meta.library_settings`**: Backward-compatible `#[serde(default)]` JSON settings storing `default_workspace`, `disable_all_online_providers`, `hide_builtin_collections`, `hide_online_collections`, `community_catalog_url`, `language` (`"en"` | `"zh-CN"`), `theme` (`"light"` | `"dark"` | `"system"`), `auto_check_updates`, `confirm_before_destructive`, `default_import_recursive`, `default_skip_duplicates`, `reduced_motion`, and `high_contrast_focus`.

## 2. Asset Durability Lifecycle

FolderPainter separates disposable caches from permanent assets and tracks deletion impact conservatively:

| Asset Tier | Location | Lifecycle & Purge Rules |
|---|---|---|
| Durable Library Assets | `%LOCALAPPDATA%\com.folderpainter.app\library_assets\<sha24>.ico` | Content-addressed multi-res `.ico` files. Survive source file deletion, collection deletion, cache clearing, and metadata removal by default. |
| Legacy Folder Assets | `%LOCALAPPDATA%\FolderPainter\{icons,custom_icons,library_icons}` and legacy `com.folderpainter.app\{icons,custom_icons,designed_icons}` | Left untouched at exact original paths (`is_legacy_preserved = 1`) so pre-existing `desktop.ini` entries stay intact. Never purged automatically. |
| Context Menu Copies | `%LOCALAPPDATA%\com.folderpainter.app\context_menu\icons\lib_<id>.ico` | Synced from pinned library icons when Explorer context menu is active; stale `lib_*.ico` files are cleaned up on unpin or deletion. |
| Disposable Provider Cache | `%LOCALAPPDATA%\com.folderpainter.app\cache\` and `legacy\cache\` | Safe to wipe at any time (`library_clear_disposable_cache`). Clearing cache never removes `library_assets\` or breaks customized folders. |
| Portable Folder Icons | `<TargetFolder>\.folderpainter.ico` | Hidden+System `.ico` written beside `desktop.ini` using relative `IconResource=.folderpainter.ico,0`. travels when folder is copied or moved. |

Before removing icon metadata in `My Library`, `library_get_deletion_impact` checks:
1. Active references in `operations` and `operation_items` (undo/redo stack),
2. Active context-menu pins (`pinned_order`),
3. Shared `icon_assets` entries referenced by remaining library icons, and
4. Legacy preserved paths (`is_legacy_preserved`).

Files failing any check are never purged even if explicit file deletion is checked, and unreferenced managed files stay on disk by default unless explicitly opted in.

## 3. Content-Validated Importing (`icon_convert.rs` & `icon_import.rs`)

All single-file and bulk/directory imports route through one validation and encoding pipeline (`prepare_icon_payload_by_content` / `inspect_import_candidate`):

1. Reject missing files, empty files, files exceeding `10 MiB`, or dimensions exceeding `8192x8192`.
2. Inspect file bytes directly rather than trusting extensions:
   - Byte streams starting with ICO magic (`00 00 01 00`) run `validate_ico_container` (verifying entry offsets, PNG/BMP DIB headers, and dimensions) and are copied verbatim into `library_assets\` (`preserved_original_ico = true`).
   - Otherwise `ImageReader::with_guessed_format()` accepts only `PNG`, `JPEG`, `WebP`, and `BMP`, centers/scales into a `256x256` RGBA canvas, and encodes a `16/32/48/256` multi-resolution `.ico` via `encode_multi_res_ico`.
   - Mislabeled files (for example plain text renamed to `.png`) or unsupported containers fail cleanly per item without aborting valid siblings.
3. Directory imports reuse `folder_icon::collect_directories_safe` to skip NTFS junctions, symlinks, hidden OS metadata (`desktop.ini`, `thumbs.db`), and protected system directories, optionally converting subfolder paths into collections and honoring `LibraryQuery` / SHA-256 duplicate checks plus cancellation tokens.

## 4. Provider Abstraction & Offline Controls (`providers.rs`)

All catalog retrieval implements `IconCatalogProvider`:
- **`LocalLibraryProvider`**: Queries local SQLite repository and collections.
- **`BuiltinPresetsProvider`**: Serves the 13 clean-room MIT procedural presets offline, hiding cleanly when `hide_builtin_collections` is enabled.
- **`FolderIcoLegacyProvider`**: Remains disabled (`is_verified = 0`) with an explicit provenance notice; cannot be enabled in settings.
- **`HttpCatalogConfig` / Authorized Remote Providers**: Gated by `disable_all_online_providers`, per-provider `enabled`/`hidden`, `hide_online_collections`, HTTPS/IP/redirect/size guards in `DownloadPolicy`, and strictly isolated disposable catalog caching in `cache\`.

## 5. Headless CLI & Explorer Pinning

Pinning an icon sets `pinned_order` in SQLite (kept independent of `is_favorite`) and syncs active context menu manifests (`id = "lib_<icon_id>"`). Both the Windows 11 `IExplorerCommand` shell extension and Classic HKCU Registry menu invoke `--context-apply lib_<icon_id> "<folder>"`, while CLI utilities `--list-favorites` and `--apply-favorite <id_or_name> <folder>...` share the exact same SQLite database and usage tracking hooks.
