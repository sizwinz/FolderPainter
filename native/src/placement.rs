//! Pure pointer/keyboard geometry for the editor. The compositor remains the
//! single renderer; guides and selected handles never enter an ICO.
use crate::{DesignOptions, Layer};
use folderpainter_lib::commands::icon_designer::{COVER_PIVOT, OVERLAY_PIVOT};

pub const ICON_SIZE: f32 = 256.;
pub const MAX_OFFSET: f32 = 256.;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Handle {
    Move,
    Scale,
    Rotate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub scale: Option<f32>,
    pub degrees: Option<f32>,
}

impl Placement {
    pub fn read(layer: Layer, design: &DesignOptions) -> Option<Self> {
        let (x, y, scale, degrees) = match layer {
            Layer::Photo => (
                design.cover_offset_x,
                design.cover_offset_y,
                design.cover_scale,
                design.cover_rotation_deg,
            ),
            Layer::Sticker => (
                Some(design.sticker_offset_x),
                Some(design.sticker_offset_y),
                Some(design.sticker_scale),
                design.sticker_rotation_deg,
            ),
            Layer::Label => (
                design.text_offset_x,
                design.text_offset_y,
                design.text_scale,
                design.text_rotation_deg,
            ),
            Layer::Color => return None,
        };
        Some(Self {
            x,
            y,
            scale,
            degrees,
        })
    }

    pub fn write(self, layer: Layer, design: &mut DesignOptions) {
        match layer {
            Layer::Photo => {
                design.cover_offset_x = self.x;
                design.cover_offset_y = self.y;
                design.cover_scale = self.scale;
                design.cover_rotation_deg = self.degrees;
            }
            Layer::Sticker => {
                design.sticker_offset_x = self.x.unwrap_or_default();
                design.sticker_offset_y = self.y.unwrap_or_default();
                design.sticker_scale = self
                    .scale
                    .unwrap_or_else(|| DesignOptions::default().sticker_scale);
                design.sticker_rotation_deg = self.degrees;
            }
            Layer::Label => {
                design.text_offset_x = self.x;
                design.text_offset_y = self.y;
                design.text_scale = self.scale;
                design.text_rotation_deg = self.degrees;
            }
            Layer::Color => {}
        }
    }

    pub fn center(self, layer: Layer) -> [f32; 2] {
        let [x, y] = if layer == Layer::Photo {
            COVER_PIVOT
        } else {
            OVERLAY_PIVOT
        };
        [
            x + self.x.unwrap_or_default(),
            y + self.y.unwrap_or_default(),
        ]
    }

    pub fn scale_range(layer: Layer) -> (f32, f32) {
        match layer {
            Layer::Photo => (0.2, 5.),
            Layer::Sticker => (0.15, 1.),
            Layer::Label => (0.35, 2.7),
            Layer::Color => (1., 1.),
        }
    }

    pub fn translate(mut self, dx: f32, dy: f32) -> Self {
        if dx != 0. {
            self.x = Some((self.x.unwrap_or_default() + dx).clamp(-MAX_OFFSET, MAX_OFFSET));
        }
        if dy != 0. {
            self.y = Some((self.y.unwrap_or_default() + dy).clamp(-MAX_OFFSET, MAX_OFFSET));
        }
        self
    }

    pub fn resize(mut self, layer: Layer, factor: f32) -> Self {
        if factor != 1. {
            let (min, max) = Self::scale_range(layer);
            self.scale = Some((self.scale.unwrap_or(1.) * factor).clamp(min, max));
        }
        self
    }

    pub fn rotate(mut self, delta: f32, snap: bool) -> Self {
        if delta != 0. {
            let mut value = self.degrees.unwrap_or_default() + delta;
            if snap {
                value = (value / 15.).round() * 15.;
            }
            self.degrees = Some((value + 180.).rem_euclid(360.) - 180.);
        }
        self
    }

    pub fn defaults(layer: Layer) -> Self {
        Self::read(layer, &DesignOptions::default()).expect("editable canvas layer")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Gesture {
    pub layer: Layer,
    pub handle: Handle,
    pub start: Placement,
    pointer_start: [f32; 2],
    pivot: [f32; 2],
}

impl Gesture {
    pub fn new(layer: Layer, handle: Handle, start: Placement, pointer: [f32; 2]) -> Self {
        Self {
            layer,
            handle,
            start,
            pointer_start: pointer,
            pivot: start.center(layer),
        }
    }
    pub fn evaluate(self, pointer: [f32; 2], snap_rotation: bool) -> Placement {
        let [dx, dy] = [
            pointer[0] - self.pointer_start[0],
            pointer[1] - self.pointer_start[1],
        ];
        if dx.abs() + dy.abs() < 0.0001 {
            return self.start;
        }
        let radial = |p: [f32; 2]| [p[0] - self.pivot[0], p[1] - self.pivot[1]];
        let [ax, ay] = radial(self.pointer_start);
        let [bx, by] = radial(pointer);
        match self.handle {
            Handle::Move => self.start.translate(dx, dy),
            Handle::Scale => {
                let begin = ax.hypot(ay);
                if begin < 2. {
                    return self.start;
                }
                self.start.resize(self.layer, bx.hypot(by) / begin)
            }
            Handle::Rotate => {
                if bx.hypot(by) < 2. {
                    return self.start;
                }
                self.start
                    .rotate((by.atan2(bx) - ay.atan2(ax)).to_degrees(), snap_rotation)
            }
        }
    }
}

// The guide also stays usable when an exact X/Y value moves the image far
// from its neutral origin. This is intentionally a placement control, not
// a bounding box for the artwork's visible pixels.
pub fn guide_point(layer: Layer, placement: Placement, handle: Handle, side: f32) -> [f32; 2] {
    let [x, y] = placement.center(layer);
    let scale = side / ICON_SIZE;
    let margin = 14.;
    let cx = (x * scale).clamp(margin + 3., side - margin - 10.);
    let cy = (y * scale).clamp(margin + 32., side - margin - 12.);
    match handle {
        Handle::Move => [cx, cy],
        Handle::Rotate => [cx, cy - 34.],
        Handle::Scale => [(cx + 33.).min(side - margin), (cy + 27.).min(side - margin)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_adds_fractional_canvas_units_and_preserves_other_parameters() {
        for layer in [Layer::Photo, Layer::Label, Layer::Sticker] {
            let start = Placement {
                x: Some(12.25),
                y: None,
                scale: Some(0.875),
                degrees: Some(13.75),
            };
            let state = Gesture::new(layer, Handle::Move, start, [120., 130.]);
            assert_eq!(state.evaluate([120., 130.], false), start);
            let moved = state.evaluate([154.5, 109.25], false);
            assert_eq!(moved.x, Some(46.75));
            assert_eq!(moved.y, Some(-20.75));
            assert_eq!(moved.scale, start.scale);
            assert_eq!(moved.degrees, start.degrees);
            let mut design = DesignOptions::default();
            moved.write(layer, &mut design);
            assert_eq!(Placement::read(layer, &design), Some(moved));
        }
    }

    #[test]
    fn rotation_and_zoom_use_the_compositor_pivots_and_affect_only_one_value() {
        let p = Placement {
            x: Some(5.),
            y: Some(6.),
            scale: Some(0.75),
            degrees: Some(15.25),
        };
        let [x, y] = p.center(Layer::Photo);
        assert_eq!([x, y], [133., 142.]);
        let rotation = Gesture::new(Layer::Photo, Handle::Rotate, p, [x + 50., y]);
        assert_eq!(
            rotation.evaluate([x, y + 50.], false),
            Placement {
                degrees: Some(105.25),
                ..p
            }
        );
        assert_eq!(
            rotation.evaluate([x, y + 50.], true),
            Placement {
                degrees: Some(105.),
                ..p
            }
        );
        let scale = Gesture::new(Layer::Photo, Handle::Scale, p, [x + 40., y]);
        assert_eq!(
            scale.evaluate([x + 80., y], false),
            Placement {
                scale: Some(1.5),
                ..p
            }
        );
        assert_eq!(scale.evaluate([x, y], false).scale, Some(0.2));
    }

    #[test]
    fn out_of_canvas_positions_clamp_safe_but_do_not_reset_scale_or_rotation() {
        let saved = Placement {
            x: Some(245.25),
            y: Some(-218.75),
            scale: Some(2.37),
            degrees: Some(-172.75),
        };
        let drag = Gesture::new(Layer::Label, Handle::Move, saved, [1., 2.]);
        assert_eq!(
            drag.evaluate([82., -59.], false),
            Placement {
                x: Some(MAX_OFFSET),
                y: Some(-MAX_OFFSET),
                ..saved
            }
        );
        for handle in [Handle::Move, Handle::Scale, Handle::Rotate] {
            assert!(
                guide_point(Layer::Label, saved, handle, 116.)
                    .iter()
                    .all(|p| *p > 0. && *p < 116.)
            );
        }
    }
}
