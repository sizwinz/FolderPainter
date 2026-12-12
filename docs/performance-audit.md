# FolderPainter Phase 5 Performance Audit and Measurements

This document records the environment, measurement methodology, baseline vs. post-optimization benchmarks, architectural bottlenecks addressed, and remaining manual Windows GUI runtime checks for Phase 5.

## 1. Test Environment and Methodology

- **Operating System:** Microsoft Windows 11 Home Single Language (Build 26300)
- **Hardware:** 13th Gen Intel(R) Core(TM) i7-13620H (16 logical cores), 23.64 GB RAM
- **Toolchain and Runtime:** `rustc 1.97.1`, `cargo 1.97.1`, `Node v26.13.1`, `tauri 2.12.5`, Microsoft Edge WebView2 `158.0.4370.61`
- **Rust Backend Benchmark:** `cargo test --manifest-path "src-tauri\Cargo.toml" --test perf_benchmark --release -- --ignored --nocapture` ([perf_benchmark.rs](../src-tauri/tests/perf_benchmark.rs)) measuring isolated temporary directories (`%TEMP%\folderpainter_perf_bench_*`) via `std::time::Instant`. User `%LOCALAPPDATA%` and `HKCU` registry keys are never touched.
- **Headless CLI Benchmark:** 5 consecutive runs of `src-tauri\target\release\folderpainter-cli.exe` timed with PowerShell `Measure-Command`.
- **Frontend Asset Audit:** Production bundle sizes reported directly from Vite (`npm run build`, `dist/assets/`).

---

## 2. Baseline vs. Post-Optimization Results

### 2.1 Rust Backend Core (`--release`)

| Benchmark Operation | Baseline (ms) | Post-Optimization (ms) | Delta | Optimization Driver |
|---|---:|---:|---:|---|
| `StorageStore::open` (cold) | 37.045 | 19.034 | -48.6% | Single `PRAGMA user_version` check & conditional migration path |
| `StorageStore::open` (warm, 5-run median) | 15.066 | 5.058 | -66.4% | Schema v4 fast-path skips `Immediate` write tx, WAL pragma, and `pragma_table_info` on warm opens (`src-tauri/src/storage/db.rs`) |
| `query_library_icons` (1,000 icons, 5-run median) | 19.096 | 12.136 | -36.4% | Replaced per-icon N+1 collection queries with chunked `fetch_collections_map_for_icons` (500 IDs/batch) (`src-tauri/src/storage/library.rs`) |
| `query_library_icons` (search `"042"`, 5-run median) | 6.514 | 4.515 | -30.7% | Batch collection hydration combined with indexed SQLite filtering |
| `tint_windows_folder` x13 presets (5-run median) | 40.541 (3.119/preset) | 25.180 (1.937/preset) | -37.9% | `OnceLock` cached `TemplatePixel` precomputed H/S/L and neutral mask in `src-tauri/src/commands/color_icons.rs` |
| `encode_multi_res_ico` | 2.596 | 3.012 | +0.416 ms (within run noise) | Switched 256px frame slice handling to `Cow::Borrowed` to eliminate redundant clone |
| `render_designed_icon_bytes` (cover + sticker) | 12.607 | 11.300 | -10.4% | Cached `FRONT_FLAP_MASK` via `OnceLock` and unified slice-based layer compositing (`src-tauri/src/commands/icon_designer.rs`) |
| `recursive_apply` (25 directories) | 192.278 (7.691/dir) | 157.442 (6.298/dir) | -18.1% | Batch intermediate Explorer notifications with `SHCNF_FLUSHNOWAIT`, flushing once at end (`src-tauri/src/shell/notify.rs`) |
| `recursive_restore` (25 directories) | 107.512 (4.300/dir) | 84.966 (3.399/dir) | -21.0% | Batched shell notification flushes + faster warm SQLite connection |
| `context_menu` provision (cold) | 97.646 | 76.627 | -21.5% | Reduced SQLite open/query overhead + shared notification helpers |
| `context_menu` manifest build | 2.953 | 2.658 | -10.0% | Reduced DB query overhead while keeping enumeration 100% local |

### 2.2 Headless CLI (`folderpainter-cli.exe --release`)

| Metric | Baseline | Post-Optimization | Delta |
|---|---:|---:|---:|
| Binary size (`folderpainter-cli.exe`) | 3.92 MB | 3.93 MB (4,123,136 bytes) | +0.01 MB (includes DirectWrite & schema v4) |
| `--help` Run 1 (cold) | 81.68 ms | 64.75 ms | -20.7% |
| `--help` 5-run values (ms) | 81.68, 30.08, 32.23, 31.19, 29.64 | 64.75, 16.80, 16.12, 25.11, 16.26 | 5-run median: 31.19 ms -> 16.80 ms (-46.1%) |
| `--list-icons --json` Run 1 (cold) | 64.06 ms | 44.30 ms | -30.8% |
| `--list-icons --json` 5-run values (ms) | 64.06, 46.67, 49.88, 47.74, 48.88 | 44.30, 30.84, 25.26, 26.53, 27.04 | 5-run median: 48.88 ms -> 27.04 ms (-44.7%) |

### 2.3 Frontend Production Bundle (`dist/assets/`)

| Bundle / Asset | Baseline | Post-Optimization | Notes |
|---|---:|---:|---|
| UI logo asset | 966.77 KB (`logo-D1Iu4GLZ.png`) | 12.97 KB (`logo-128-B3qfsdEV.png`, 13,281 bytes) | Replaced oversized `989,968`-byte `src/assets/logo.png` in UI chrome with 128px PNG (`-98.7%`) |
| Main entry JS | 476.38 KB (`index-D2X7MGBD.js`) | 399.36 KB (`index-BkDwpexq.js`, 408,947 bytes) | `-16.2%` initial JS after splitting secondary tabs/modals via `React.lazy` even with new i18n, Settings, and Designer features |
| Main CSS | 72.26 KB (`index-cHS6SnTU.css`) | 74.43 KB (`index-54D-i8xK.css`, 76,217 bytes) | Adds `.reduced-motion`, `.high-contrast-focus`, Settings, and Designer layer controls |
| Lazy chunk: `IconDesignerTab` | In main bundle | 63.58 KB (65,111 bytes) | Loaded only when user opens Designer tab |
| Lazy chunk: `ContextMenuModal` | In main bundle | 27.63 KB (28,296 bytes) | Loaded only when opening Context Menu modal |
| Lazy chunk: `IconLibraryTab` | In main bundle | 23.50 KB (24,062 bytes) | Loaded only when opening Catalog / Packs tab |
| Lazy chunk: `SettingsModal` | N/A | 17.72 KB (18,146 bytes) | Loaded only when opening Settings modal |

---

## 3. UI Runtime & Rendering Optimizations Implemented

- **Bounded In-Memory Image Cache (`src/components/CachedIconImage.tsx`):** Capped LRU blob/URL cache at `MAX_CACHE_ENTRIES = 250`, revoking evicted `blob:` object URLs to prevent unbounded memory growth while browsing large libraries. Inline `data:`, `blob:`, `asset:`, and `asset.localhost` URIs resolve synchronously without spawning redundant Cache Storage (`caches.open`) or `fetch` overhead.
- **Debounced & Sequence-Guarded Library Queries (`src/components/MyLibraryTab.tsx`):** Applied a `180 ms` debounce on search input paired with a monotonic `fetchSeqRef` counter so stale async Tauri IPC query results cannot overwrite newer filters.
- **Progressive Collection Rendering (`src/components/MyLibraryTab.tsx`):** Mounts `80` grid items initially and expands incrementally via `IntersectionObserver` or explicit "Show more", keeping DOM node counts bounded for 1,000+ icon libraries.
- **1:1 Designer Preview Parity (`src/components/IconDesignerTab.tsx`):** Aligned preview sticker positioning (`y = 154 + stickerOffsetY - size / 2`, `size = 256 * stickerScale`) to match Rust `render_designed_icon_bytes` compositing coordinates and cached base geometry in memory.

---

## 4. Packaging Sizes & Unmeasured Runtime Scope (Limitations)

- **Historical Pre-Phase-5 Release Sizes (`src-tauri/target/release/bundle/`):** `0.2.5` artifacts in the workspace measure `4.08 MB` (`4,280,252` bytes) for NSIS (`FolderPainter_0.2.5_x64-setup.exe`) and `5.32 MB` (`5,582,848` bytes) for MSI (`FolderPainter_0.2.5_x64_en-US.msi`). Full Phase 5 `npm run tauri build` bundle packaging was not executed locally because WiX Toolset and private signing certificates/keys (`TAURI_SIGNING_PRIVATE_KEY`, Authenticode OV/EV certificate) are not provisioned on this workstation.
- **Live GUI & Shell Timings Not Measured Headlessly:** Cold/warm interactive WebView2 window paint time, long-session WebView2 working-set RAM, idle CPU, drag FPS in Designer, and real Windows 10/11 Explorer right-click menu open latency were intentionally not fabricated or automated against the live desktop shell. Verify those manually before release:
  1. Launch built `folderpainter.exe` cold and warm, checking **Task Manager** (`Details` / `Processes`) for working set RAM and `< 1%` idle CPU after settling.
  2. Open **My Library** with 1,000+ imported/generated icons, scroll and type search filters, and confirm smooth scrolling with zero stale results.
  3. Open **Icon Designer**, test layer visibility toggles, Text & Badge DirectWrite system font selector, pointer drag, and keyboard nudge (`Arrow` keys).
  4. Right-click test folders in Windows Explorer (Windows 10 Classic menu and Windows 11 top-level `IExplorerCommand`) and confirm instant menu appearance with zero network stalls.
