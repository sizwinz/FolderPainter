//! Stable source metadata for transform guides. Pixel scans happen once in
//! the background (at import/reopen or when the label text actually changes),
//! never during a drag or a frame's layout.
use crate::placement::{ICON_SIZE, Placement};
use crate::{DesignOptions, Layer, NativeBridge};
use folderpainter_core::commands::icon_designer::{COVER_PIVOT, OVERLAY_PIVOT};
use gpui::{Bounds, Pixels, point, px, size};

const MASK_SIDE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AssetShape {
    dimensions: [f32; 2],
    // Normalized source alpha bounds; max is the exclusive edge.
    low: [f32; 2],
    high: [f32; 2],
    occupancy: [u16; MASK_SIDE],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Guide {
    pub center: [f32; 2],
    pub low: [f32; 2],
    pub high: [f32; 2],
    pub degrees: f32,
    source_pivot: [f32; 2],
    dimensions: [f32; 2],
    occupancy: [u16; MASK_SIDE],
}

impl Guide {
    pub(super) fn screen(self, canvas: Bounds<Pixels>) -> (gpui::Point<Pixels>, Bounds<Pixels>) {
        let unit = f32::from(canvas.size.width) / ICON_SIZE;
        let center = point(
            canvas.origin.x + px(self.center[0] * unit),
            canvas.origin.y + px(self.center[1] * unit),
        );
        let low = point(px(self.low[0] * unit), px(self.low[1] * unit));
        let extent = size(
            px((self.high[0] - self.low[0]) * unit),
            px((self.high[1] - self.low[1]) * unit),
        );
        (center, Bounds::new(low, extent))
    }

    pub(super) fn hit(self, canvas_position: [f32; 2]) -> bool {
        let [x, y] = [
            canvas_position[0] - self.center[0],
            canvas_position[1] - self.center[1],
        ];
        let (s, c) = self.degrees.to_radians().sin_cos();
        let [x, y] = [c * x + s * y, -s * x + c * y];
        if x < self.low[0] || x >= self.high[0] || y < self.low[1] || y >= self.high[1] {
            return false;
        }
        let x = (x / self.dimensions[0] + self.source_pivot[0]) * MASK_SIDE as f32;
        let y = (y / self.dimensions[1] + self.source_pivot[1]) * MASK_SIDE as f32;
        let x = x.floor() as usize;
        let y = y.floor() as usize;
        self.occupancy
            .get(y)
            .is_some_and(|row| x < MASK_SIDE && row & (1 << x) != 0)
    }
}

impl AssetShape {
    pub(super) fn from_url(url: &str) -> Result<Self, String> {
        let png = NativeBridge::decode_preview(url)?;
        Self::from_png(&png)
    }

    pub(super) fn from_png(png: &[u8]) -> Result<Self, String> {
        let rgba = image::load_from_memory_with_format(png, image::ImageFormat::Png)
            .map_err(|e| format!("Could not read the layer image: {e}"))?
            .into_rgba8();
        Self::scan(&rgba).ok_or_else(|| "That layer is entirely transparent.".to_owned())
    }

    fn scan(rgba: &image::RgbaImage) -> Option<Self> {
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let mut low = [w, h];
        let mut high = [0, 0];
        let mut occupancy = [0; MASK_SIDE];
        for (x, y, pixel) in rgba.enumerate_pixels().filter(|(_, _, p)| p[3] >= 4) {
            let _ = pixel;
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x + 1), high[1].max(y + 1)];
            let col = x as usize * MASK_SIDE / w as usize;
            let row = y as usize * MASK_SIDE / h as usize;
            occupancy[row] |= 1 << col;
            // Very small (ICO) inputs map a single source pixel to multiple
            // mask cells. Fill the entire represented source pixel interval.
            if w < MASK_SIDE as u32 || h < MASK_SIDE as u32 {
                let right = ((x as usize + 1) * MASK_SIDE)
                    .div_ceil(w as usize)
                    .min(MASK_SIDE);
                let bottom = ((y as usize + 1) * MASK_SIDE)
                    .div_ceil(h as usize)
                    .min(MASK_SIDE);
                for cells in &mut occupancy[row..bottom] {
                    for col in col..right {
                        *cells |= 1 << col;
                    }
                }
            }
        }
        if high[0] == 0 {
            return None;
        }
        let normalized = |p: [u32; 2]| [p[0] as f32 / w as f32, p[1] as f32 / h as f32];
        Some(Self {
            dimensions: [w as f32, h as f32],
            low: normalized(low),
            high: normalized(high),
            occupancy,
        })
    }

    // Keep alignment with the backend's composition, including non-square
    // stickers, transparent margins, and a label pivot below image center.
    pub(super) fn guide(self, layer: Layer, p: Placement, cover_contain: bool) -> Guide {
        let [w, h] = self.dimensions;
        let s = p.scale.unwrap_or(1.);
        let (dimensions, source_pivot) = match layer {
            Layer::Photo => {
                let fit = if cover_contain {
                    (224. / w).min(148. / h)
                } else {
                    (224. / w).max(148. / h)
                };
                (
                    [(w * fit * s).round().max(1.), (h * fit * s).round().max(1.)],
                    [0.5, 0.5],
                )
            }
            Layer::Sticker => {
                let extent = (ICON_SIZE * s).round();
                let uniform = extent / w.max(h);
                (
                    [(w * uniform).round().max(1.), (h * uniform).round().max(1.)],
                    [0.5, 0.5],
                )
            }
            Layer::Label => (
                [ICON_SIZE * s; 2],
                [OVERLAY_PIVOT[0] / ICON_SIZE, OVERLAY_PIVOT[1] / ICON_SIZE],
            ),
            Layer::Color => ([1.; 2], COVER_PIVOT.map(|pivot| pivot / ICON_SIZE)),
        };
        let map = |p: [f32; 2]| {
            [
                (p[0] - source_pivot[0]) * dimensions[0],
                (p[1] - source_pivot[1]) * dimensions[1],
            ]
        };
        Guide {
            center: p.center(layer),
            low: map(self.low),
            high: map(self.high),
            degrees: p.degrees.unwrap_or_default(),
            source_pivot,
            dimensions,
            occupancy: self.occupancy,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct LayerAssets {
    pub cover: Option<AssetShape>,
    pub label: Option<AssetShape>,
    pub stickers: Vec<Option<AssetShape>>,
}

impl LayerAssets {
    pub(super) fn from_design(d: &DesignOptions) -> Self {
        Self {
            cover: d
                .custom_cover_data_url
                .as_deref()
                .and_then(|url| AssetShape::from_url(url).ok()),
            label: d
                .text_overlay_data_url
                .as_deref()
                .and_then(|url| AssetShape::from_url(url).ok()),
            stickers: d
                .sticker_layers
                .as_deref()
                .unwrap_or_default()
                .iter()
                .map(|sticker| AssetShape::from_url(&sticker.data_url).ok())
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticker_geometry_ignores_transparent_padding_and_uses_clockwise_rotation() {
        let mut pixels = image::RgbaImage::new(20, 10);
        for y in 2..8 {
            for x in 10..19 {
                pixels.put_pixel(x, y, image::Rgba([250, 10, 50, 255]));
            }
        }
        let p = Placement {
            x: Some(2.25),
            y: Some(-4.),
            scale: Some(0.5),
            degrees: Some(90.),
        };
        let g = AssetShape::scan(&pixels)
            .unwrap()
            .guide(Layer::Sticker, p, false);
        assert_eq!(g.center, [130.25, 150.]);
        assert!(g.low[0].abs() < 0.001);
        assert!((g.high[0] - 57.6).abs() < 0.001);
        assert!(g.hit([130.25, 170.]));
        assert!(!g.hit([130.25, 124.]));
        assert!(!g.hit([161.25, 170.]));
    }

    #[test]
    fn paint_guides_do_not_exist_for_transparent_assets() {
        assert_eq!(AssetShape::scan(&image::RgbaImage::new(28, 32)), None);
    }

    #[test]
    fn single_source_pixel_covers_the_entire_mask_when_scaled() {
        let shape = AssetShape::scan(&image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([1, 2, 3, 255]),
        ))
        .unwrap();
        let p = Placement {
            x: None,
            y: None,
            scale: Some(1.),
            degrees: None,
        };
        let g = shape.guide(Layer::Sticker, p, false);
        assert!(g.hit([10., 30.]));
        assert!(g.hit([222., 200.]));
    }
}
