# Private personal testing: legacy Community providers

This is a **non-production**, default-off mode. The reviewed Sameera gallery keeps its own eligibility and preferences. In an ordinary or installed build, Folder11 and Minecraft11 remain unavailable. Only the explicit `personal-community-testing` build can offer these sources, never together with `installed-shell`. The backend also admits requests only from a separate local `gpui-preview/personal-community-lab` profile, not an installed profile or an ordinary explicit-path opener.

Creator approval for FolderPainter redistribution is pending for Folder11 and Minecraft11. Source credits do not grant redistribution rights.

## What it permits

1. Acknowledge the selected source’s personal-use notice to enable it. Consent is independent for each source and the pinned revision; there is no global Offline Lock switch. Entering the screen or changing filters does not make a request.
2. Explicitly load a source catalog. That request retrieves **metadata only**, no thumbnails or background artwork. Select an individual item to request one pinned ICO; no batch loading, Save Offline collection button, proxies or redirects are provided for these sources.
3. Selecting one artwork stages its verified preview. Click **Apply to folder** to review and paint the selected local folders; **Save to My Icons** is optional. Direct Apply records the usual Undo/Redo operation and source credit in the private profile without creating a library entry or downloading again. Picking a different provider or disabling it disarms the old selection. Disabling a source does not undo an earlier folder change.
4. Personal-test icons **cannot be exported in a folder pack**, even if another item in the same library refers to byte-identical artwork. The normal package inspection/export and CLI share that restriction. Nothing is bundled, re-hosted, uploaded or published by this mode.

## Exact original sources, not redistribution approvals

- **Folder11:** public [Folder11 authors / personal-use notice](https://github.com/icon11-community/Folder11). Metadata and binaries come from the separate original [icon11-community/Folder-Ico repository at cfcf32794c8273dcebb8ecfe331257e5c64ff25e](https://github.com/icon11-community/Folder-Ico/tree/cfcf32794c8273dcebb8ecfe331257e5c64ff25e). This GitHub repository is not the removed Teorex service. The pinned `Folder11.json` is Git object `aa142bd0b55060bef31cb3f984bcabc59011f0d6` (1,308,613 bytes); the exact pinned tree is `77e5da48241bfd43fa600d9b82bfbf5869c44a5a`. The index's normal top-level category, attribution, history exclusion and `dalps` author deduplication are retained. The app never requests an index-supplied mutable URL: it joins the exact case-preserved `ico/*.ico` path against the pinned tree, then builds a fresh commit-pinned raw URL. The source's personal-use terms do not grant FolderPainter redistribution permission.
- **Minecraft11:** [dalps/minecraft11 at f3bc647c7e78d55902d2638539691d8c6ea54874](https://github.com/dalps/minecraft11/tree/f3bc647c7e78d55902d2638539691d8c6ea54874), pinned tree `db77f2818a7eb1430736bf78662a4c4ddd0c89ba`. It uses the 53 original top-level `ico/*.ico` entries, without bundling or fetching unrelated PNGs. Upstream CC0 does not grant rights over the underlying Mojang textures or marks; the UI and saved attribution say so.

The two allowed network hosts are `api.github.com` (pinned Git trees) and `raw.githubusercontent.com` (pinned Folder11 index and selected ICO). The downloader explicitly disables proxies and redirects, rejects nonpublic addresses, limits byte counts and requires an exact Git blob digest from the pinned source. Selected artwork additionally requires strict ICO validation and at most a 256 px preview. Git SHA-1 is used only to match legacy Git objects; each local library asset retains its separate SHA-256. The mode does not assume any new right to distribute or re-license artwork. Unknown origins and independently hosted provider URLs are not accepted.

Evidence for this patch is synthetic for binary downloads, applying to a disposable folder and pack-export denial; the actual official tree/index structure and pins were independently checked without downloading real artwork. Verify a user-selected icon under ordinary Windows networking before claiming runtime success. No installer or update channel is part of this test.

## Native test entry point

Build from the repository root with `cargo build --manifest-path native/Cargo.toml --locked --features personal-community-testing`. Open **Icons & Packs → Community**. Use the source switcher for Sameera, Folder11, or Minecraft11. For Folder11 or Minecraft11, read its notice, then opt in. Load the metadata index separately, use Previous and Next to browse, and select one item for preview. The unsigned rewrite-branch test build uses its own app identity and profile; stay on a disposable folder for Apply/Undo tests.
