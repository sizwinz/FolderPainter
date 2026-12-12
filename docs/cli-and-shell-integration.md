# FolderPainter CLI and Explorer Shell Integration Guide

FolderPainter provides two Windows executables backed by the same SQLite database (`%LOCALAPPDATA%\com.folderpainter.app\folderpainter.db`):

1. **`folderpainter-cli.exe`**: Dedicated Windows console-subsystem automation binary. Recommended for PowerShell, Command Prompt, batch files, CI scripts, and external launchers because shells wait synchronously for completion and receive standard output/error streams and exit codes natively without launching a GUI window.
2. **`FolderPainter.exe`**: Main GUI desktop binary (`windows_subsystem = "windows"`). Handles both normal desktop launches and headless flags cleanly (using `AttachConsole(ATTACH_PARENT_PROCESS)` when invoked from a terminal without output redirection), so Windows Explorer context-menu verbs and older scripts invoking `FolderPainter.exe` continue working identically.

All CLI apply and restore commands run completely offline without contacting remote services and participate directly in FolderPainter's SQLite WAL history, usage counters, and Undo/Redo stack.

---

## 1. Public CLI Command Reference

### Applying and Restoring Icons

```powershell
# Apply a saved My Library icon by stable ID
folderpainter-cli.exe --apply-icon "3f9a7d2c-..." "C:\Projects"

# Apply to multiple folders recursively using portable folder-local icons (.folderpainter.ico)
folderpainter-cli.exe --apply-icon "3f9a7d2c-..." "C:\Projects" "D:\Work Spaces" --recursive --portable --json

# Validate/convert a local .ico, .png, .jpg, .webp, or .bmp image and apply
# (Multi-resolution .ico binaries are preserved verbatim; raster images are converted and stored durably)
folderpainter-cli.exe --apply-file "C:\Icons\custom.png" "C:\Projects"

# Apply a built-in clean-room color preset (accepts ID, display name, or short alias such as "blue")
folderpainter-cli.exe --apply-preset "blue" "C:\Projects"
folderpainter-cli.exe --apply-preset "crimson_red" "C:\Projects" -r

# Restore default Windows folder icon(s)
folderpainter-cli.exe --restore "C:\Projects"
folderpainter-cli.exe --restore "C:\Projects" "D:\Archive" --recursive --json
```

### Querying State and Library Data

```powershell
# List all saved icons in My Library (tab-separated or JSON)
folderpainter-cli.exe --list-icons
folderpainter-cli.exe --list-icons --json

# List favorited icons (tab-separated preserves legacy format; add --json for structured JSON)
folderpainter-cli.exe --list-favorites
folderpainter-cli.exe --list-favorites --json

# List user collections
folderpainter-cli.exe --list-collections --json

# Inspect a folder's current desktop.ini icon assignment
folderpainter-cli.exe --get-current-icon "C:\Projects" --json
```

### GUI Launch Flags

```powershell
# Open the FolderPainter GUI focused on a directory
FolderPainter.exe --folder "C:\Projects"

# Launch or focus FolderPainter directly inside the My Library importer
FolderPainter.exe --import-folder "C:\DownloadedIcons"
```

### Legacy Context-Menu Flags (Preserved for Backward Compatibility)

- `--context-apply <preset_id|lib:<id>> <folder...>` (also accepts `--recursive`, `--portable`, `--json`)
- `--context-restore <folder...>` (also accepts `--recursive`, `--json`)
- `--apply-favorite <icon-id-or-exact-name> <folder...>`
- `--context-register-classic` (registers Classic HKCU context menu if the user has not opted out)
- `--uninstall-cleanup` (removes HKCU Classic context menu entries during non-upgrade uninstall)

### Flags and Quoting Rules

- `--recursive`, `-r`: Traverse child directories safely while skipping NTFS junctions, symlinks, reparse points, and protected system folders.
- `--portable`: Copy the icon into each target folder as hidden+system `.folderpainter.ico` and write a relative `IconResource=.folderpainter.ico,0` entry in `desktop.ini`.
- `--json`: Format structured output on `stdout` (and structured `{ "ok": false, "code": ..., "error": "..." }` diagnostics on `stderr`).
- `--`: Stop flag parsing so file or directory names beginning with `-` are treated literally as positional arguments.
- **Unicode and Spaces:** Wrap paths containing spaces or Unicode characters in quotes. FolderPainter normalizes trailing backslashes cleanly (while keeping drive roots such as `D:\` intact).

### Exit Codes

| Exit Code | Meaning |
| --- | --- |
| `0` | All requested operations and folders succeeded. |
| `1` | Operational error, missing asset, missing folder, or partial multi-folder failure (when `--json` is passed, `stdout` contains per-folder outcomes including both succeeded and failed directories). |
| `2` | Invalid command syntax, conflicting commands, missing required arguments, or unknown option. |

### JSON Output Examples

**`--get-current-icon "C:\Projects" --json`**

```json
{
  "folder": "C:\\Projects",
  "has_custom_icon": true,
  "icon_resource": "C:\\Users\\You\\AppData\\Local\\com.folderpainter.app\\library_assets\\ab12...ico,0",
  "icon_index": 0,
  "resolved_path": "C:\\Users\\You\\AppData\\Local\\com.folderpainter.app\\library_assets\\ab12...ico",
  "resolved_exists": true
}
```

**Partial Multi-Folder Failure (`--apply-preset blue "C:\Ok" "C:\Missing" --json`)**

```json
{
  "action": "apply-preset",
  "recursive": false,
  "portable": false,
  "succeeded_folders": 1,
  "failed_folders": 1,
  "results": [
    {
      "folder": "C:\\Ok",
      "status": "completed",
      "succeeded": 1,
      "failed": 0,
      "skipped": 0,
      "rolled_back": 0,
      "operation_id": "...",
      "error": null
    },
    {
      "folder": "C:\\Missing",
      "status": "failed",
      "succeeded": 0,
      "failed": 1,
      "skipped": 0,
      "rolled_back": 0,
      "operation_id": "",
      "error": "Target folder does not exist: C:\\Missing"
    }
  ]
}
```

---

## 2. Native Windows Explorer Integration Architecture

FolderPainter supports three integration modes configured in **Explorer Menu -> Integration**:

1. **Classic Explorer Submenu (`classic`)**: Per-user `HKCU\Software\Classes\Directory\shell\FolderPainter` and `Directory\Background\shell\FolderPainter` pointing via `ExtendedSubCommandsKey` to `Directory\ContextMenus\FolderPainter\shell` with sequential `{:03}_{id}` subkeys and `CommandFlags = 0x20` section dividers. Requires no admin privileges.
2. **Windows 11 Top-Level Menu (`win11_modern`)**: Registers the Sparse MSIX package (`AppxManifest.xml`) hosting `folderpainter_shell_ext.dll` (`IExplorerCommand`). Explorer reads the atomically written manifest (`%LOCALAPPDATA%\com.folderpainter.app\context_menu\menu.json`, v2 schema) without launching the GUI, hitting SQLite migrations, decoding heavy images, or making network requests while Explorer opens menus.
3. **Disabled (`off`)**: Removes Explorer verbs and sets `classic_opt_out = true` in settings so application launches, startup syncs, or installer updates never silently re-enable a menu the user intentionally turned off.

### Windows 11 Flyout Depth Limitation

Windows 11's primary Explorer command host truncates third-level nested cascading menus. To remain reliable on both Windows 10 and Windows 11 without fragile UI workarounds, FolderPainter places configured sections (Pinned Icons, Favorites, Recent Icons, Color Presets, Folder Actions) in one ordered menu level separated by native separators (`ECF_ISSEPARATOR` in COM `IExplorerCommand` and `CommandFlags = 0x20` in Classic Registry).

---

## 3. Nilesoft Shell Integration (`shell.nss`)

Users of **Nilesoft Shell** (`https://nilesoft.org`) can integrate FolderPainter actions directly into their custom `shell.nss` without FolderPainter bundling Nilesoft or modifying its installation files automatically.

> Note on quoting: Adjust the executable path below to match your FolderPainter install location (`%LOCALAPPDATA%\FolderPainter\FolderPainter.exe` for per-user NSIS installs, or place `folderpainter-cli.exe` on `PATH`). Passing `window='hidden'` keeps headless CLI calls invisible in Explorer.

### Verified Static Configuration Example (`shell.nss`)

```nss
// FolderPainter custom menu block for Nilesoft Shell (add to shell.nss or import '*.nss')
menu(type='dir|back' mode='multiple' title='FolderPainter' image='%LOCALAPPDATA%\FolderPainter\FolderPainter.exe')
{
    // Quick Color Presets
    item(title='Cobalt Blue' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--apply-preset cobalt_blue @sel' window='hidden')
    item(title='Crimson Red' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--apply-preset crimson_red @sel' window='hidden')
    item(title='Emerald Green' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--apply-preset emerald_green @sel' window='hidden')
    item(title='Graphite Black' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--apply-preset graphite_black @sel' window='hidden')

    separator

    // Apply a specific My Library icon by stable ID (obtain ID via: folderpainter-cli.exe --list-icons --json)
    // item(title='Projects Badge' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--apply-icon "REPLACE-WITH-ICON-UUID" @sel' window='hidden')

    // Apply a standalone local .ico or raster file cleanly
    // item(title='Team Icon (.ico)' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--apply-file "C:\Icons\team.ico" @sel' window='hidden')

    separator

    // Restore & Open FolderPainter Actions
    item(title='Restore Default Icon' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--restore @sel' window='hidden')
    item(title='Restore Recursively' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--restore --recursive @sel' window='hidden')
    item(title='Import Icons...' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--import-folder @sel(1)')
    item(title='Open FolderPainter' cmd='"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe"' args='--folder @sel(1)')
}
```

### Multi-Selection Quoting Verification

Nilesoft Shell's `@sel` macro expands selected folder paths quoted automatically, while `@sel(1)` passes the first selected folder (or current background directory). Because FolderPainter's CLI parser iterates every folder argument after the subcommand flag and applies icons across the entire batch sequentially before updating shared SQLite undo history, passing `@sel` paints or restores multiple selected folders in a single invocation.

### Verified Limitation: Dynamic Favorites Synchronization in `.nss`

Nilesoft Shell `.nss` files are declarative configuration scripts evaluated in-process when Explorer builds menus. While Nilesoft supports built-in expressions, `io.file.read(...)`, and `import 'file.nss'`, its `.nss` DSL does **not** execute arbitrary JSON queries against external CLI processes or procedurally iterate runtime stdout lists to materialize dynamic menu items inside Explorer.

If you want your FolderPainter **Favorites** mirrored inside Nilesoft Shell, generate a small `.nss` file on demand using `folderpainter-cli.exe --list-favorites --json` and `import` it inside `shell.nss`:

```powershell
# Export FolderPainter favorites into a Nilesoft-importable snippet
$favs = & "path\to\folderpainter-cli.exe" --list-favorites --json | ConvertFrom-Json
$lines = foreach ($icon in $favs) {
    $safeTitle = $icon.display_name -replace "'", "''"
    $safeIco = $icon.file_path
    "item(title='$safeTitle' image='$safeIco' cmd='`"%LOCALAPPDATA%\FolderPainter\FolderPainter.exe`"' args='--apply-icon `"$($icon.id)`" @sel' window='hidden')"
}
$lines | Set-Content -Encoding UTF8 "$env:ProgramFiles\Nilesoft Shell\imports\folderpainter_favorites.nss"
```

Then include `import 'imports\folderpainter_favorites.nss'` inside the `menu(...)` block of your `shell.nss`. Re-run the PowerShell script whenever you add or remove favorites cleanly without sacrificing Explorer responsiveness.
