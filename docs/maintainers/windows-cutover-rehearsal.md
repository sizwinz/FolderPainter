# Can FolderPainter replace v0.4.1? A Windows tester's checklist

**Yes, manual evidence counts.** A ZIP can prove that the UI works, not that existing users can upgrade. Run **P1–P3** on the isolated preview now. Run **R1–R5** separately on disposable Windows 10 and 11 x64 VMs with a standard test account. Never use a personal profile, folders, registry or signing keys. Green CI, an installer exit code, or a restored VM snapshot is not a substitute for the observation requested below.

## Identify the exact build

1. Use the ZIP from the **Native GPUI Windows** Actions run for the candidate commit. Record the run URL and full commit; extract into an empty directory. For installed tests, also record installer family, version, source and hash for **each** artifact. Start from the real [v0.4.1 release](https://github.com/sizwinz/FolderPainter/releases/tag/v0.4.1) (`79b34744067e1ca53de5ae44e686dc79c029ac12`), not moving `main`.
2. From the extracted preview directory, run these **read-only** PowerShell commands. They don't launch the app or change a profile:

   ```powershell
   Get-FileHash -Algorithm SHA256 -LiteralPath '.\FolderPainter-GPUI.exe'
   Get-CimInstance Win32_OperatingSystem | Select-Object Caption, BuildNumber, OSArchitecture
   ```

   Compare the EXE hash with the independent expected hash for that EXE, if one was provided. A ZIP digest belongs to the ZIP, not the EXE. Stop on any mismatch. Without an independently supplied expected hash, record **observed only**, not **verified**. Hashes identify bytes; installers/update payloads must also meet their own signature and trust requirements.

## Preview: what you can prove today

| ID | Try this in a disposable workspace | Pass looks like |
| --- | --- | --- |
| P1 — Open and edit | Launch normally, initially offline. At 100% and 150% DPI, select a disposable folder. Drag the hue slider, transform cover/text, change text color, add two stickers. Save, close and reopen the design. Repeat a text edit using IME at 200% if available. | No blank or flickering changes. Correct target and preview, usable handles/keyboard, and the saved layers match after restart. Capture a short recording for lag or composition errors. |
| P2 — Gallery | Enable the available personal sources in the **preview**, then open Icons & Packs → Community. Browse Sameera, Folder11 and Minecraft11. Scroll; apply one to a test folder **without** saving it. Go offline and reopen previously loaded artwork. | Visible thumbnails load without clicking each tile; cached art remains usable offline. My Icons doesn't show starter art as user saves. This does not grant distribution rights or establish which sources may ship in a public installer. |
| P3 — Explorer icon and history | Create a test folder with a space and a Unicode character. Keep an unrelated test file inside it. Apply, inspect in Explorer, Undo, Redo, Restore Default. Reopen History and the folder after restarting the app. | Icon and before/after History agree, unrelated contents survive, and the final icon matches the expected state. This validates a manually opened folder, **not** context-menu registration. |

## Library browsing regression check

Use a disposable profile with enough icons to overflow the grid. Check at normal and compact window sizes.

- **My Icons:** With more than 24 saved icons, wheel over the grid, then drag its visible scrollbar thumb to the bottom and back. Only the icons move; the title, search, filters and Organize controls stay in place. Search for an icon from the last screen. Switch between All, Favorites and a collection; the new results start at the top without missing or repeated icons.
- **Icons & Packs → Symbols:** Choose Files & Folders, scroll beyond the first 128 results with the wheel and scrollbar, and select a symbol from a later row. The search and category controls stay put, and the preview matches the selected symbol. Resize, change categories, then try Home, End and Page Down in the grid.
- **Saved icon cards:** Outside Organize, each card has just a pencil (Rename) and a star (Favorite). Select one icon, then use the star on a different icon: only its favorite state should change, not the preview. Tab to the star and press Space once; it should toggle once. Rename with the pencil, first canceling, then saving; reopen My Icons and verify the saved name. Click a saved custom design's thumbnail and use **Edit design** in the selected-item toolbar to reopen it.
- **Removal is separate:** In Organize, select a disposable saved design. Remove it **from a collection** and verify it remains in All. Then try **Remove from My Icons**, cancel once, and confirm. Only the saved entry should disappear; a folder already painted with it should keep its icon.

## Installed, portable and recovery: prerequisites

- Create a clean VM snapshot; disable shared writable host folders. Seed a v0.4.1 fixture with an editable design, a pin, a setting, a history entry and a painted non-ASCII folder containing an unrelated file. Note any WebView-only template separately. Close all related processes. Make a cold backup of the profile, managed assets **and test folder state** (these include changes outside the profile), plus a pre-upgrade VM snapshot. Keep an untouched copy. See [cold-profile details](native-profile-upgrade-rehearsal.md).
- At `84b4450` the [installed startup guard](../../native/src/launch_ui.rs) refuses installed profiles, and the updater core verifies manifests/signatures but does not install. **R1/R5 are blocked for the unsigned preview.** Do not rename the EXE, turn off validation, change a public feed, or expose private signing keys to the VM to make them pass.
- For R1 use two distinct increasing, signed candidates with release-compatible identity and installer family. The signer supplies artifacts and public verification material; neither tester nor VM needs a private key. The stock [v0.4.1 configuration](https://github.com/sizwinz/FolderPainter/blob/79b34744067e1ca53de5ae44e686dc79c029ac12/src-tauri/tauri.conf.json#L67-L72) and [updater call](https://github.com/sizwinz/FolderPainter/blob/79b34744067e1ca53de5ae44e686dc79c029ac12/src/hooks/useUpdater.ts#L39-L44) target the public feed. Simply hosting a staging manifest does **not** redirect that binary. If the exact stock client cannot reach the signed candidate by a reviewed, isolated route without weakening trust or altering production, mark that leg **BLOCKED**. A staging-configured client tests the mechanism only; manually running an installer tests installer migration only. Label both honestly.

| ID | Try this on a fresh snapshot fork per lane | Pass looks like |
| --- | --- | --- |
| R1 — Installed upgrade | Separately for NSIS and MSI (en-US and zh-CN), initiate v0.4.1 → signed GPUI #1 from the app. Restart, then initiate #1 → signed GPUI #2. | The expected binary/version starts after both hops. Same profile, editable design, pins, preferences and history remain usable. No duplicate install, silent installer-family switch or legacy process writing to the profile. |
| R2 — Shell | In separate forks use Classic on Win10/11; test Modern separately on Win11 with its trusted package, and repeat with integration Off. Use real Explorer on both a selected folder and its background. Apply/Open, exercise the supported repair, restart Explorer, try again. | Correct menu only, intended folder only; Open doesn't paint. An existing Off stays Off. Normal activity and Undo still work after restart. A registry key by itself is not evidence. See [shell acceptance](native-explorer-acceptance.md). |
| R3 — Interrupted Apply, Undo and Redo | For each action start a fresh fork. Seed a multi-folder operation with observable progress. End **only the test app** mid-operation from Task Manager. In separate forks repeat with a hard power-off of **the disposable VM only**. Restart; inspect History, test folders, icon files/links, unrelated content, and whether further writes are permitted. | Confirm the interruption happened in flight. Completed-before-stop is **NOT EXERCISED**, not PASS. App either reconciles outcomes against durable evidence or clearly flags uncertainty and blocks unsafe writes. No silent replay, lost collateral data or false success. Record the recovery outcome, not just “reopened.” |
| R4 — Cold rollback | After a native-only edit, close all writers. Preserve the edited test state separately. Following the candidate's rollback procedure, restore the pre-native version, verified cold profile, assets and affected test-folder state. Reopen v0.4.1 and exercise original design and Undo/Redo. | Original data/folder state usable; the edited copy wasn't silently overwritten. Do not point the old app at native recovery markers. Reverting the VM checkpoint is emergency cleanup, **not** evidence the product rollback succeeded. |
| R5 — Portable upgrade | In a separate clean VM fork repeat #1 → #2 and rollback starting with the actual v0.4.1 portable ZIP and its adjacent `portable.ini`/data. Use the specified portable update mechanism; record each observed hop. | No fallback to an installer; no installed-profile or Explorer registration writes. Portable data stays beside the portable app. A manual binary swap is not an in-app update test. |

## What to send back

One line per ID **and** OS/package lane: `P/R ID | PASS / FAIL / BLOCKED / NOT EXERCISED | commit + run | artifact and EXE SHA-256 | OS build, scale, package | observed vs expected | redacted evidence`. A brief clip or screenshot is enough for a visible result; for migration/recovery include before/after fixture checks and which update path actually ran. Do not share complete SQLite databases, registry dumps, secrets, or personal paths. Only mark the corresponding [release gate](native-release-gates.md) complete for the exact artifact and lane tested.
