//! Rasterize a badge for the existing Rust icon compositor. Persist the
//! original label separately; this PNG is only the disposable render layer.
use std::sync::LazyLock;

use base64::prelude::{BASE64_STANDARD, Engine as _};
use icu_properties::{CodePointSetData, props::EmojiPresentation};
use image::{GrayImage, Luma, imageops};
use resvg::{tiny_skia, usvg};
use unicode_segmentation::UnicodeSegmentation;

pub const DEFAULT_FILL: &str = "#FFFFFF";
const SIZE: u32 = 256;
const MAX_GRAPHEMES: usize = 16;
const NO_GLYPH: &str = "An installed font couldn't draw this label. Try different text or emoji.";

// Reuse GPUI's SVG text stack for shaping, fallback, and color emoji. Index
// installed fonts once, not on each keystroke. No bundled or downloaded fonts.
static FONTS: LazyLock<usvg::Options<'static>> = LazyLock::new(|| {
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options
});

// Give emoji their own shaping run. A ZWJ sequence such as 👩🏽‍💻 may
// become one glyph, which simple character-by-character fallback cannot do.
// y="0" starts a new SVG text chunk while continuing the horizontal advance.
fn svg_runs(text: &str) -> String {
    let emoji = CodePointSetData::new::<EmojiPresentation>();
    let mut runs = String::new();
    let mut previous = None;
    for grapheme in text.graphemes(true) {
        let use_emoji = !grapheme.contains('\u{fe0e}')
            && (grapheme.contains('\u{fe0f}') || grapheme.chars().any(|c| emoji.contains(c)));
        if previous != Some(use_emoji) {
            if previous.is_some() {
                runs.push_str("</tspan>");
            }
            runs.push_str(if use_emoji {
                r#"<tspan y="0" font-weight="400" font-family="Segoe UI Emoji, Noto Color Emoji, Apple Color Emoji, Segoe UI Symbol, sans-serif">"#
            } else {
                r#"<tspan y="0">"#
            });
            previous = Some(use_emoji);
        }
        // Label input is plain text, never SVG markup.
        for ch in grapheme.chars() {
            match ch {
                '&' => runs.push_str("&amp;"),
                '<' => runs.push_str("&lt;"),
                '>' => runs.push_str("&gt;"),
                _ => runs.push(ch),
            }
        }
    }
    runs.push_str("</tspan>");
    runs
}

/// Returns a transparent 256px PNG data URL for DesignOptions::text_overlay_data_url.
/// The icon compositor uses this layer as-is, without any positioning or scaling.
pub fn render_label(text: &str, fill: &str) -> Result<String, String> {
    // Bound combining sequences too: one grapheme may contain many code points.
    if text.len() > 512 || text.graphemes(true).count() > MAX_GRAPHEMES {
        return Err(format!(
            "Use a shorter label (up to {MAX_GRAPHEMES} characters)."
        ));
    }
    if text.chars().any(char::is_control) || text.trim().is_empty() {
        return Err("Enter a single line of text or emoji.".into());
    }

    // The only color interpolated into this SVG is canonical six-digit RGB.
    let fill = folderpainter_core::native_bridge::NativeBridge::normalize_text_color(fill)?;
    let runs = svg_runs(text.trim());
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256">
        <text xml:space="preserve" fill="{fill}" font-size="76" font-weight="700"
        font-family="Segoe UI, Noto Sans, DejaVu Sans, Arial, sans-serif">{runs}</text></svg>"#
    );
    let tree = usvg::Tree::from_str(&svg, &FONTS).map_err(|e| format!("Can't draw label: {e}"))?;
    let [usvg::Node::Text(label)] = tree.root().children() else {
        return Err(NO_GLYPH.into());
    };
    // Don't paint a replacement box if the OS lacks a glyph.
    if label
        .layouted()
        .iter()
        .flat_map(|span| &span.positioned_glyphs)
        .any(|g| g.id.0 == 0)
    {
        return Err(NO_GLYPH.into());
    }

    // Fit the actual ink (including accents and emoji), not the font's baseline.
    // The front pocket is centered at (128, 154) in icon_designer.rs.
    let ink = label.flattened().bounding_box();
    if ink.width() <= 0.0 || ink.height() <= 0.0 {
        return Err(NO_GLYPH.into());
    }
    let scale = (200.0 / ink.width()).min(86.0 / ink.height()).min(1.0);
    let transform = tiny_skia::Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        128.0 - scale * (ink.x() + ink.width() / 2.0),
        154.0 - scale * (ink.y() + ink.height() / 2.0),
    );
    let mut layer = tiny_skia::Pixmap::new(SIZE, SIZE).ok_or("Couldn't allocate label image.")?;
    resvg::render(&tree, transform, &mut layer.as_mut());
    if layer.pixels().iter().all(|p| p.alpha() == 0) {
        return Err(NO_GLYPH.into());
    }

    // Composite a soft dark shadow behind the label for pale folder shades.
    // tiny-skia stores premultiplied channels: a black shadow adds only alpha.
    let alpha = GrayImage::from_fn(SIZE, SIZE, |x, y| {
        Luma([layer.pixels()[(y * SIZE + x) as usize].alpha()])
    });
    let shadow = imageops::blur(&alpha, 2.0);
    let (pixels, _) = layer.data_mut().as_chunks_mut::<4>();
    for (p, &a) in pixels
        .iter_mut()
        .skip(2 * SIZE as usize)
        .zip(shadow.as_raw())
    {
        p[3] += ((255 - p[3]) as f32 * 0.35 * a as f32 / 255.0).round() as u8;
    }
    let png = layer
        .encode_png()
        .map_err(|e| format!("Can't encode label: {e}"))?;
    Ok(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(png)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(text: &str, fill: &str) -> image::RgbaImage {
        let url = render_label(text, fill).expect("render label");
        let png = BASE64_STANDARD
            .decode(url.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .unwrap()
            .to_rgba8()
    }

    #[test]
    fn reject_blank_multiline_or_unbounded_labels() {
        for bad in [
            "",
            "  ",
            "one\ntwo",
            "a\0b",
            "12345678901234567",
            &"x\u{301}".repeat(200),
        ] {
            assert!(render_label(bad, DEFAULT_FILL).is_err());
        }
    }

    #[test]
    fn preserve_joined_emoji_and_escape_markup() {
        let runs = svg_runs("R&D 👩🏽‍💻 <v1>");
        assert_eq!(runs.matches("<tspan ").count(), 3);
        assert!(runs.contains("R&amp;D "));
        assert!(runs.contains(">👩🏽‍💻</tspan>"));
        assert!(runs.contains("&lt;v1&gt;"));
    }

    #[test]
    fn exact_fill_preserves_alpha_and_rejects_injection() {
        let white = rendered("WORK", DEFAULT_FILL);
        let custom = rendered("WORK", "#12ABCD");
        assert!(custom.pixels().any(|p| p.0 == [0x12, 0xab, 0xcd, 255]));
        assert!(white.pixels().any(|p| p.0 == [255, 255, 255, 255]));
        assert!(
            white
                .pixels()
                .zip(custom.pixels())
                .all(|(a, b)| a[3] == b[3])
        );
        assert_ne!(white.as_raw(), custom.as_raw());
        assert!(render_label("WORK", "red\" stroke=\"green").is_err());
    }

    #[test]
    fn a_colored_label_reopens_from_a_disposable_library() {
        use folderpainter_core::{native_bridge::*, storage::paths::AppPaths};

        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_roots(temp.path().join("profile"), temp.path().join("legacy"));
        let text = "WORK";
        let fill = "#BB507C";
        let draft = DesignOptions {
            show_base: false,
            show_text: true,
            text_color_hex: Some(fill.into()),
            text_overlay_data_url: Some(render_label(text, fill).unwrap()),
            ..DesignOptions::default()
        };
        let expected = NativeBridge::preview_design_canvas(&draft).unwrap();
        assert!(expected.pixels().any(|p| p.0 == [0xbb, 0x50, 0x7c, 255]));
        let id = NativeBridge::open_with_paths(paths.clone())
            .unwrap()
            .save_design_with_badge(&draft, text)
            .unwrap()
            .id;
        let bridge = NativeBridge::open_with_paths(paths).unwrap();
        let saved = bridge
            .library(&LibraryQuery::default())
            .unwrap()
            .into_iter()
            .find(|icon| icon.id == id)
            .unwrap();
        let raw = saved.design_json.unwrap();
        let mut reopened = NativeBridge::load_design(&raw).unwrap();
        let badge = NativeBridge::badge_text(&raw).unwrap();
        assert_eq!(badge, text);
        assert_eq!(reopened.text_color_hex.as_deref(), Some(fill));
        reopened.text_overlay_data_url = Some(render_label(&badge, fill).unwrap());
        assert_eq!(
            NativeBridge::preview_design_canvas(&reopened).unwrap(),
            expected
        );

        reopened.hue = 203.0;
        assert_eq!(
            NativeBridge::preview_design_canvas(&reopened).unwrap(),
            expected
        );
        reopened.text_rotation_deg = Some(90.0);
        let rotated = NativeBridge::preview_design_canvas(&reopened).unwrap();
        assert_ne!(rotated, expected);
        assert!(rotated.pixels().any(|p| p.0 == [0xbb, 0x50, 0x7c, 255]));
    }

    #[test]
    fn fit_badges_to_the_front_pocket() {
        for text in ["WORK", "<R&D>", "WWWWWWWWWWWWWWWW", "e\u{301}"] {
            let image = rendered(text, DEFAULT_FILL);
            assert_eq!(image.dimensions(), (SIZE, SIZE));
            let (mut x0, mut x1, mut y0, mut y1) = (SIZE, 0, SIZE, 0);
            for (x, y, p) in image.enumerate_pixels() {
                if p[3] > 0 {
                    assert!((16..240).contains(&x) && (100..210).contains(&y));
                }
                if p[3] >= 128 {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
            assert!(x0 < x1 && y0 < y1);
            assert!((x0 + x1).abs_diff(255) <= 4);
            assert!((y0 + y1).abs_diff(307) <= 4);
        }
    }
}
