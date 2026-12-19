# Legacy v0.4.1 designer compatibility (native)

This is a copy-only check, not an automatic data upgrade. Keep the saved ICO, original design JSON, and existing folder assignments. A legacy review never authorizes **Update Saved Design**; native document revision checks are separate. My Icons and the selected folder’s Edit Design action show the original and any verified copy in a review sheet. No provider, WebView browser-state storage, profile admission or release code is used.

## Why the original font matters

In [stable v0.4.1](https://github.com/sizwinz/FolderPainter/commit/79b34744067e1ca53de5ae44e686dc79c029ac12), IconDesignerTab stores the label text, named font, bold/italic, color, size, position, and visibility. designerPresets renders the text with the WebView's Canvas2D: its font fallback stack, 500/700 weights, middle baseline, 12–96px sizing, up to three lines, and blur/offset produce a full 256px label raster. The raster is passed to the compositor but is **not** saved with normal legacy design documents. Native ordinary text instead uses a different font/shaping/ink-fit/shadow pipeline. A family-name match is not proof of the old face, fallback, glyph or raster. The font check uses only caller-supplied family names and never loads or downloads a font for approximation.

## Supported evidence

- Older plain layers can seed a new editable copy when their embedded sources reconstruct every pixel in the original 256, 48, 32, and 16px ICO frames. A hidden old badge remains in the original; a visible-layer copy cannot reveal it.
- If a legacy badge is already embedded as a transparent text layer, a verified match can carry that frozen artwork with the other recovered layers. Normal v0.4.1 saves did not include that raster.
- If the old document explicitly disabled the base, cover, and sticker, the visible badge-only ICO contains the isolated artwork. Its verified frozen raster can be moved, scaled or rotated in a new copy. It is **not editable text**. Leave the editable text input blank unless the user explicitly replaces the artwork.
- A composite styled badge without its original raster is not reconstructible from its settings alone. Show the untouched original image, then direct text/font changes to v0.4.1 in its original font environment. Missing cover/sticker art and old symbolic vector/emoji IDs likewise remain preserved, not guessed or fetched.
- For a painted folder, the copy route only opens the exact managed library source matched at selection time. A missing or changed source keeps the old icon visible without a copy. Neither a document path nor the folder’s arbitrary desktop.ini path is followed for re-edit.
- A managed-library review checks the recorded SHA and exact original authored ICO frame layout. No saved cover/sticker paths or external assets are followed. If an original ICO is outside the managed library, the caller must deliberately supply its verified bytes. The four-frame comparison certifies initial appearance, not editable characters, exact future layout, or Windows Explorer behavior.

Headless regression lane:

    cargo test --locked --manifest-path src-tauri/Cargo.toml --no-default-features --lib native_bridge::legacy_design::tests

The fixtures are synthetic renders using the shared compositor and the legacy metadata/layout. The original Windows WebView font renderer, the live user profile, and Windows Explorer were not tested here. Those are separate production gates.
