# Creating and Contributing Icon Packs

Contributors and designers can build shareable `.folderpack` bundles without modifying FolderPainter's Rust or TypeScript source code.

---

## 1. Artwork & Icon Quality Guidelines

1. **Multi-Resolution `.ico` Containers:** Include standard Windows Explorer bitmap/PNG frames (`16x16`, `32x32`, `48x48`, and `256x256`) in each `.ico` file so icons stay sharp across Explorer Details, Medium/Large Tiles, and Extra Large previews. FolderPainter validates every frame via `validate_ico_container` and preserves valid multi-res `.ico` binaries byte-for-byte.
2. **File Budgets:** Keep individual `.ico` binaries compact (typically `40 KB - 250 KB`, strict limit `10 MiB`), and keep an entire pack under `50 MiB` compressed (`<= 250` icons).
3. **Clean Previews:** Optionally include a `preview.png` (up to `2048x2048` PNG, `< 4 MiB`) at the pack root. If omitted, FolderPainter automatically synthesizes a preview grid from up to 6 pack icons during import or export.

---

## 2. Licensing & Attribution Requirements

Before distributing or submitting a pack:

- Only include original artwork you created or third-party assets carrying explicit redistribution-friendly licenses (`MIT`, `CC0-1.0`, `CC-BY-4.0`, `ISC`, `Apache-2.0`).
- Preserve copyright notices and attribution strings verbatim inside the root `LICENSE` file and `manifest.json` (`license.id`, `license.text_file`, `license.attribution`).
- **Respect Trademarks:** Avoid embedding trademarked company logos, commercial product marks, or proprietary system bitmap extractions unless you have written authorization or clearly permitted brand guidelines. Generic symbols (for example Lucide/Feather ISC/MIT icons, geometric shapes, typography badges) avoid copyright and trademark risk.
- **Exporting Existing Collections:** When exporting a collection from **My Library -> Export Pack**, FolderPainter audits every icon's provenance (`builtin-presets` clean-room vs imported/third-party assets) and requires explicit acknowledgment whenever imported or unverified items are included.

---

## 3. Building a Pack

### Option A: Export Directly From FolderPainter (GUI or CLI)

1. Organize your `.ico` icons into a collection in **My Library** (importing PNG/WebP/BMP images converts them automatically to crisp 16/32/48/256 `.ico` assets; `.ico` imports keep their original frames).
2. Click **Export Pack** in the My Library toolbar (or select specific icons and choose **Export Pack** in the bulk bar).
3. Fill in Pack Name, slug ID, Version, Author details, License ID, Attribution, and Tags, review any provenance notices, and save `<pack-id>.folderpack`.

Or via the contributor CLI:

```powershell
folderpainter-cli.exe --export-pack "Developer Custom" "C:\Packs\dev-custom.folderpack" `
  --pack-id dev-custom `
  --pack-name "Developer Custom" `
  --pack-author "Your Name" `
  --pack-license "MIT" `
  --pack-version "1.0.0" `
  --ack-license `
  --json
```

### Option B: Assemble Manually From Any Build Tool or Script

See [docs/examples/developer-essentials/](examples/developer-essentials/manifest.json) for a concrete working reference.

1. Place `.ico` files in `icons/`.
2. Compute exact lowercase hex SHA-256 hashes for every `.ico` file:
   ```powershell
   Get-FileHash .\icons\*.ico -Algorithm SHA256 | Select-Object Path, Hash
   ```
3. Write `manifest.json` (`format_version: "1.0"`) and `LICENSE` at the root directory (plus optional `preview.png`).
4. Zip the contents at root level (so `manifest.json` is directly at the root of the archive, NOT nested inside an extra outer folder) and rename the `.zip` extension to `.folderpack`.

---

## 4. Validating Your Pack Before Sharing

Run FolderPainter's contributor validation CLI against your built `.folderpack` file:

```powershell
# Validate ZIP security checks, manifest schema, SHA-256 digests, and ICO containers
folderpainter-cli.exe --validate-pack "C:\Packs\my-pack.folderpack"

# Inspect full structured validation result as JSON (for CI checks)
folderpainter-cli.exe --validate-pack "C:\Packs\my-pack.folderpack" --json
```

Verify:
- Exit code is `0` with `"valid": true` and `0` warnings.
- Every icon entry shows expected dimensions/variant count in `--validate-pack --json` output.
- Test installation locally with `folderpainter-cli.exe --import-pack "C:\Packs\my-pack.folderpack"` or drag-and-drop the `.folderpack` onto FolderPainter.

---

## 5. Community Catalog Submission & Moderation Standards

Repositories or curated static JSON catalogs hosting FolderPainter community packs should enforce the following baseline moderation checks prior to merging index PRs:

1. **Automated CI Validation:** Run `folderpainter-cli.exe --validate-pack` on every `.folderpack` referenced in an index PR and verify its archive SHA-256 matches `packs[].sha256` and exact `byte_size`.
2. **HTTPS Hosting Only:** Host pack downloads and catalog JSON over `https://` without open redirects or URL-shortener indirection.
3. **Clean License Review:** Verify `LICENSE` inside the `.folderpack` matches `packs[].license_id` in the index, excludes unverified commercial scrapes (for example proprietary OS/app artwork), and documents upstream notices clearly.
4. **No Executable Content:** Reject any archive failing strict file-type allowlisting, symlink checks, or compression ratio/budget caps.
5. **Version Discipline:** Bump `version` monotonically (`1.0.0` -> `1.0.1` -> `1.1.0`) so existing installations detect updates safely without breaking user-modified icons or desktop folder assignments.
