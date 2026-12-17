# Existing preferences in the native FolderPainter shell

Compared on 2026-12-17: FolderPainter v0.4.1 tag (peeled commit
`79b34744067e1ca53de5ae44e686dc79c029ac12`) and native baseline
`6ce0b5d1037d00e4320d9327a13909fa1f608ed9`. The React source tree at
that baseline is unchanged from the tag. The fixtures use synthetic data; they
do not establish upgrade compatibility with a real Windows or WebView2 profile.

## Shared settings and records

- **Installed:** SQLite `folderpainter.db → app_meta.library_settings`
  supplies the existing JSON fields. **Portable:** the same metadata is the
  base, with the existing `[Settings]` values in portable.ini or FolderPainter.ini
  taking precedence. No data format, store, update policy, or shell admission
  change is needed to present the stored settings.
- **Theme:** the legacy React shell reads and writes `light`, `dark`, or
  `system`. Native now follows the theme in shared settings, including the
  legacy light fallback for missing/invalid values. Case/whitespace handling
  is presentation only. System follows the native window appearance. No
  browser-theme reconciliation is emulated: **installed** legacy localStorage
  could take precedence and normally reconciled to SQLite, but a failed save
  can leave it unmatched. **Portable** normally used the nonempty effective
  INI/database theme regardless of browser cache (a valid browser preference
  was the fallback only if that effective theme was empty).
- **Startup workspace:** ordinary launches use the stored first view:
  `presets` → Colors; `designer` → Create; `my_library` → My Icons;
  `catalog` → Gallery. v0.4.1 called the last workspace Icons & Packs, but
  its default subview was Gallery. The corresponding native Gallery only
  reads approved bundled/local artwork. An explicit Explorer launch uses its
  existing folder/import flow; interrupted changes always take priority and
  show History. Unknown workspace identifiers fall back to Colors.
- **Saved custom colors:** Colors' saved entries are library icons with
  `source_type = generated_color`, assets, and design JSON. They aren't
  WebView swatches. The native shell exposes those rows in My Icons, not the
  same embedded saved-colors list as v0.4.1. Drawing previews or selecting an
  item doesn't count as having used it. The separate Recent filter reads
  `icons.last_used_at` and now orders by last *application*, as v0.4.1's
  default Recent filter did. This is distinct from History/Undo, which uses
  the operation journal. The live icon/folder selection and currently
  visited tab were React state, not a persisted preference.
- **Preserved versus applied:** high-contrast focus, duplicate import
  handling, and recursive import defaults are consumed. Existing fields such
  as language, reduced_motion, auto_check_updates, and the legacy
  catalog/discovery controls remain in settings. Retention is not evidence
  that translated native UI, reduced-motion preferences, update checks or
  retired provider controls have parity. The GPUI source has no equivalent
  to the legacy global CSS reduced-motion class. Do not infer actual OS-level
  animations from this audit, bypass native review dialogs because an old
  destructive-confirmation setting was off, or enable network sources just
  because a legacy preference allowed them.

## Legacy UI-only values (exact keys)

These are the complete application localStorage allowlist from the v0.4.1
source. The native shell does not read, write or scrape this storage:

| Key | Stable read/write behavior | Native handling |
| --- | --- | --- |
| `folderpainter_theme` | Committed Light/Dark/System cache; invalid cache entries ignored. Theme previews aren't persisted. | Uses shared backend theme only. An unreconciled browser value needs explicit handling. |
| `folderpainter_language` | Language UI cache, normalized by i18n.tsx. The shared setting normally wins after startup. | Backend value retained; native translations not established. |
| `folderpainter_sidebar_width` | Rounded number string, clamped 220–440; default 264. | No persistence for this legacy layout dimension. |
| `folderpainter_preview_size` | Rounded number string, clamped 56–160; default 96. | No equivalent persisted sizing control. |
| `folderpainter_icon_grid_size` | Rounded number string, clamped 80–176; default 112. | The new grids use their own layout. |
| `folderpainter_custom_design_presets` | JSON array of named entries with `id`, `name`, and `doc`. The stable writer keeps at most 24; documents can include paths, data URLs, text, emoji, and layer settings. | Templates saved only here do not appear in the native library. No automatic parsing, external asset open, or conversion. |

Source: `src/App.tsx`, `src/hooks/useTheme.ts`,
`src/lib/i18n.tsx`, `src/lib/designerPresets.ts`,
`src/components/{IconSizeControl,IconDesignerTab,ColorWheel,IconLibraryTab,MyLibraryTab,SettingsModal}.tsx`,
and `src-tauri/src/storage/{library,portable}.rs`.

v0.4.1 exposes **no theme JSON or general preference export/import**. A
FolderPainter icon/pack export (`.folderpack`) is not such a file; it exports
selected library content. A custom designer template can be opened with
v0.4.1 and explicitly saved as a My Icons design before testing, then
verified as a saved design on a copy. Do not assume that importing an
icon/pack recreates the old template list or browser sizing. If an explicit
handoff for browser-only values is added later, take only known user-selected
values, never a full WebView profile, and review asset handling separately.

## Test before release

1. In an isolated disposable Windows user/VM and a separate extracted
   v0.4.1 portable copy, exercise Light, Dark and System, a non-default
   workspace, high-contrast focus, the two import defaults, and Reduced Motion
   and Language. Restart v0.4.1 once. Test at least two saved colors applied
   in the opposite order from creation and at least one browser-only
   designer template not yet saved to My Icons. Record which settings are
   present and which are actually used.
2. Verify the installed and portable sources independently on *copies*;
   use an approved lab bridge/upgrade path, not the public preview pointed at
   either copied profile. The ordinary preview intentionally stores its own
   data. Do not remove the production admission guard to make a test pass.
3. Confirm the settings screens and saved colors on the resulting native
   build, Recent order, System appearance changes, recovery priority, and
   both ordinary startup and an explicit Explorer import/target request.
   Confirm actual title bar theme and keyboard/accessibility behavior. Verify
   browser-only presets separately with stable v0.4.1 after the copy/upgrade;
   no promise of their seamless transfer without a specific test and bridge.
4. Compare the old copies' DB/INI/WebView bytes (when quiescent) and test
   opening v0.4.1 again. Keep native reads separate from any consented
   preference saves. Profile changes or installer testing never run on the
   user's actual profile, Explorer registration, files, or registry.

The Rust fixtures in `native/src/preferences.rs` exercise exact v0.4.1
field names, portable override precedence, ordinary vs explicit/recovery
routing decisions, theme resolution, and generated-color plus Recent reads
through the real native bridge. They open only disposable roots. They don't
run v0.4.1 on Windows, inspect WebView storage, emulate its theme cache, or
prove that restored settings are plumbed through Windows installers.
