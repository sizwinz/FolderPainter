//! FolderPainter's original, locally rendered navigation and action marks.
//! Parent controls own the accessible name; these images are decorative.

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui::{Div, Image, ImageFormat, div, img, prelude::*, px};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Glyph {
    Folder,
    Add,
    Paint,
    Create,
    Library,
    Packs,
    History,
    Settings,
    Undo,
    Redo,
    Check,
    Arrow,
    Save,
    Download,
    Close,
    Trash,
    Photo,
    Sticker,
    Label,
    Pencil,
    Star,
    StarFilled,
    Chevron,
    ChevronDown,
    ChevronUp,
    External,
    Eye,
    EyeOff,
}

impl Glyph {
    fn geometry(self) -> &'static str {
        match self {
            Self::Folder => {
                r#"<path d="M3.3 9.1V7.5a2.3 2.3 0 0 1 2.3-2.3h4.2l2.7 2.5h5.9a2.3 2.3 0 0 1 2.3 2.3v6.8a2.3 2.3 0 0 1-2.3 2.3H5.6a2.3 2.3 0 0 1-2.3-2.3V9.1Zm.3 1.8h16.8"/>"#
            }
            Self::Add => r#"<path d="M12 5.9v12.2M5.9 12h12.2"/>"#,
            Self::Paint => {
                r#"<g transform="rotate(44 12 12)"><path d="M8.4 5.4c0-1 .8-1.8 1.8-1.8h3.6c1 0 1.8.8 1.8 1.8v6.3H8.4V5.4Zm0 3.3h7.2m-5.1 3v6.9a1.5 1.5 0 0 0 3 0v-6.9"/></g>"#
            }
            Self::Create => {
                r#"<path d="m5 17.8 9.4-9.4 2.8 2.8-9.4 9.4a2 2 0 0 1-2.8-2.8Zm6.8-6.8 2.8 2.8M5.8 4.3v5.4M3.1 7h5.4m9.4 9.1v4.6m-2.3-2.3h4.6m-1-14.7v4.6m-2.3-2.3h4.6"/>"#
            }
            Self::Library => {
                r#"<path d="M3.5 5.8h4.3v12.8H3.5zm4.3-.9h4.5v13.7H7.8zm5.7 1.8 4-1.3 3.9 11.8-4 1.3-3.9-11.8Z"/>"#
            }
            Self::Packs => {
                r#"<path d="m12 3.9 8.5 4.4v7.4L12 20.1l-8.5-4.4V8.3L12 3.9Zm0 8.8v7.2m-8.3-11.4 8.3 4.2 8.3-4.2M8 6l8.3 4.3"/>"#
            }
            Self::History => {
                r#"<path d="M4.2 10.5a8 8 0 1 1 .8 5.6m-.8-5.6V5.9m0 4.6h4.6m3.4-3.2v5.1l2.7 1.7"/>"#
            }
            Self::Settings => {
                r#"<path d="M4 6.3h3.2m4 0H20M4 12h8.9m4 0H20M4 17.7h4.3m4 0H20"/><circle cx="9.2" cy="6.3" r="1.95"/><circle cx="14.9" cy="12" r="1.95"/><circle cx="10.3" cy="17.7" r="1.95"/>"#
            }
            Self::Undo => r#"<path d="M9 7.6 4.4 12 9 16.4M4.7 12h10.1c3.5 0 5.2 2 5.2 5.3"/>"#,
            Self::Redo => r#"<path d="m15 7.6 4.6 4.4-4.6 4.4m4.3-4.4H9.2C5.7 12 4 14 4 17.3"/>"#,
            Self::Check => r#"<path d="m5.2 12.4 4.4 4.4 9.2-9.6"/>"#,
            Self::Arrow => r#"<path d="M4.9 12h13.9m-5.2-5.3 5.4 5.3-5.4 5.3"/>"#,
            Self::Save => {
                r#"<path d="M7.2 4.1h9.6c.9 0 1.6.7 1.6 1.6v13.9l-6.4-4.1-6.4 4.1V5.7c0-.9.7-1.6 1.6-1.6Z"/>"#
            }
            Self::Download => r#"<path d="M12 4.5v10.5m0 0-4.2-4.2M12 15l4.2-4.2M4.8 18.8h14.4"/>"#,
            Self::Close => r#"<path d="m6.5 6.5 11 11m0-11-11 11"/>"#,
            Self::Trash => {
                r#"<path d="M4.8 7.2h14.4M9 7.2V4.4h6v2.8m2.9 0-.8 11.1a1.7 1.7 0 0 1-1.7 1.6H8.6a1.7 1.7 0 0 1-1.7-1.6L6.1 7.2m4.3 3.5v5.6m3.2-5.6v5.6"/>"#
            }
            Self::Photo => {
                r#"<rect x="3.3" y="4.6" width="17.4" height="14.8" rx="2.7"/><circle cx="8.7" cy="9.2" r="1.3"/><path d="m4 16.7 4.6-4 3.1 2.6 4.2-4.5 4.6 4.2"/>"#
            }
            Self::Sticker => {
                r#"<path d="M12.8 20.4h-1.6a8.4 8.4 0 0 1 0-16.8h1.6a7.6 7.6 0 0 1 7.6 7.6v1.6l-7.6 7.6Zm0 0v-4.9a2.7 2.7 0 0 1 2.7-2.7h4.9M8.1 12.9c.7 1 1.6 1.5 2.7 1.6m-2.7-5h.1m4.6 0h.1"/>"#
            }
            Self::Label => r#"<path d="M5.5 6.3V4.9h13v1.4M12 5v14.1m-3.4 0h6.8"/>"#,
            Self::Pencil => {
                r#"<path d="m4.2 19.8 1-4.9 10.9-10.8a1.7 1.7 0 0 1 2.4 0l1.4 1.4a1.7 1.7 0 0 1 0 2.4L9 18.7l-4.8 1.1Zm10-13.7 3.8 3.8"/>"#
            }
            Self::Star | Self::StarFilled => {
                r#"<path d="m12 3.9 2.5 5 5.6.8-4.1 3.9 1 5.7-5-2.7-5 2.7 1-5.7-4.1-3.9 5.6-.8L12 3.9Z"/>"#
            }
            Self::External => {
                r#"<path d="M13.3 4.5h6.2v6.2m-.3-5.9-8.4 8.4M9.5 6H6a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-3.5"/>"#
            }
            Self::Chevron => r#"<path d="m9 6.4 5.7 5.6L9 17.6"/>"#,
            Self::ChevronDown => r#"<path d="m6.4 9.5 5.6 5.6 5.6-5.6"/>"#,
            Self::ChevronUp => r#"<path d="m6.4 14.5 5.6-5.6 5.6 5.6"/>"#,
            Self::Eye => {
                r#"<path d="M2.6 12s3.5-6 9.4-6 9.4 6 9.4 6-3.5 6-9.4 6-9.4-6-9.4-6Z"/><circle cx="12" cy="12" r="2.7"/>"#
            }
            Self::EyeOff => {
                r#"<path d="M9.9 5.3A9.7 9.7 0 0 1 12 5c5.9 0 9.4 7 9.4 7a16.8 16.8 0 0 1-2.5 3.4m-3.6 2.1A9.8 9.8 0 0 1 12 19c-5.9 0-9.4-7-9.4-7a16.6 16.6 0 0 1 3.7-4.5M9.9 9.9a3 3 0 0 0 4.2 4.2M3.5 3.5l17 17"/>"#
            }
        }
    }

    fn svg(self, color: u32) -> Vec<u8> {
        // GPUI’s 2× SVG rasterization keeps the same 24-unit stroke proportions at all toolbar sizes.
        let masked = color & 0x00ff_ffff;
        let fill = if self == Self::StarFilled {
            format!("#{masked:06x}")
        } else {
            "none".into()
        };
        let stroke_width = if self == Self::StarFilled {
            "1.5"
        } else {
            "1.8"
        };
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g stroke="#{masked:06x}" stroke-width="{stroke_width}" stroke-linecap="round" stroke-linejoin="round" fill="{fill}">{geometry}</g></svg>"##,
            geometry = self.geometry(),
        )
        .into_bytes()
    }
}

thread_local! {
    static IMAGES: RefCell<HashMap<(Glyph, u32), Arc<Image>>> = RefCell::new(HashMap::new());
}

fn glyph_image(id: Glyph, color: u32) -> Arc<Image> {
    IMAGES.with_borrow_mut(|cache| {
        // Usual callers use two palettes, but keep the cache bounded for animated themes.
        if cache.len() >= 128 && !cache.contains_key(&(id, color)) {
            cache.clear();
        }
        cache
            .entry((id, color))
            .or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, id.svg(color))))
            .clone()
    })
}

/// Place a decorative icon inside a labeled toolbar control.
pub fn glyph(id: Glyph, color: u32, size: f32) -> Div {
    let image = glyph_image(id, color & 0x00ff_ffff);
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(img(image).size_full())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{DevicePixels, Size, SvgRenderer};

    #[test]
    fn all_glyphs_rasterize_without_clipping_or_external_assets() {
        let renderer = SvgRenderer::new(Arc::new(()));
        for id in [
            Glyph::Folder,
            Glyph::Add,
            Glyph::Paint,
            Glyph::Create,
            Glyph::Library,
            Glyph::Packs,
            Glyph::History,
            Glyph::Settings,
            Glyph::Undo,
            Glyph::Redo,
            Glyph::Check,
            Glyph::Arrow,
            Glyph::Save,
            Glyph::Download,
            Glyph::Close,
            Glyph::Photo,
            Glyph::Sticker,
            Glyph::Label,
            Glyph::Pencil,
            Glyph::Star,
            Glyph::StarFilled,
            Glyph::Chevron,
            Glyph::ChevronDown,
            Glyph::ChevronUp,
            Glyph::Eye,
            Glyph::EyeOff,
        ] {
            let image = renderer.render_single_frame(&id.svg(0x75bdab), 1.).unwrap();
            assert_eq!(image.size(0), Size::new(DevicePixels(48), DevicePixels(48)));
            let pixels = image.as_bytes(0).unwrap();
            let opacity = |x: usize, y: usize| pixels[(y * 48 + x) * 4 + 3];
            assert!(
                pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0),
                "{id:?}"
            );
            for axis in 0..48 {
                assert_eq!(opacity(0, axis), 0, "{id:?} clipped left");
                assert_eq!(opacity(47, axis), 0, "{id:?} clipped right");
                assert_eq!(opacity(axis, 0), 0, "{id:?} clipped top");
                assert_eq!(opacity(axis, 47), 0, "{id:?} clipped bottom");
            }
        }
    }

    #[test]
    fn repeated_mark_reuses_the_image_and_theme_colors_get_new_images() {
        let mint = glyph_image(Glyph::Paint, 0x75bdab);
        assert!(Arc::ptr_eq(&mint, &glyph_image(Glyph::Paint, 0x75bdab)));
        assert_ne!(mint.id(), glyph_image(Glyph::Paint, 0x344a42).id());
    }
}
