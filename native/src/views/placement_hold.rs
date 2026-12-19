//! Pure selection geometry plus presentation-only GPUI paint for the Create canvas.
//!
//! Artwork coordinates and resize transactions belong to the compositor/controller.
//! This module keeps the guide reachable even when an oversized or translated
//! layer extends beyond the canvas. No guide is part of a generated folder icon.

use super::Theme;
use gpui::{Bounds, PathBuilder, Pixels, Point, Window, fill, point, px, rgb, size};

pub(super) const CORNER_HIT_SIDE: f32 = 26.0;
pub(super) const ROTATE_HIT_SIDE: f32 = 26.0;
pub(super) const TOOLBAR_WIDTH: f32 = 72.0;
pub(super) const TOOLBAR_HEIGHT: f32 = 36.0;

const GRIP_SIDE: f32 = 11.0;
const ROTATE_SIDE: f32 = 20.0;
const CONTROL_INSET: f32 = CORNER_HIT_SIDE / 2.0 + 3.0;
const STEM_LENGTH: f32 = 24.0;
const MIN_FRAME_EDGE: f32 = 34.0;
const BAR_GAP: f32 = 7.0;
const KNOB_GAP: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pt(f32, f32);

impl Pt {
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }

    fn minus(self, other: Self) -> Self {
        Self(self.0 - other.0, self.1 - other.1)
    }

    fn mul(self, factor: f32) -> Self {
        Self(self.0 * factor, self.1 * factor)
    }

    fn length(self) -> f32 {
        self.0.hypot(self.1)
    }

    fn cross(self, other: Self) -> f32 {
        self.0 * other.1 - self.1 * other.0
    }

    fn screen(self) -> Point<Pixels> {
        point(px(self.0), px(self.1))
    }
}

impl From<Point<Pixels>> for Pt {
    fn from(p: Point<Pixels>) -> Self {
        Self(f32::from(p.x), f32::from(p.y))
    }
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl From<Bounds<Pixels>> for Rect {
    fn from(b: Bounds<Pixels>) -> Self {
        Self {
            left: f32::from(b.left()),
            top: f32::from(b.top()),
            right: f32::from(b.right()),
            bottom: f32::from(b.bottom()),
        }
    }
}

impl Rect {
    fn of_quad(p: [Pt; 4]) -> Self {
        let [left, right] = p
            .map(|v| v.0)
            .into_iter()
            .fold([f32::INFINITY, f32::NEG_INFINITY], |[min, max], v| {
                [min.min(v), max.max(v)]
            });
        let [top, bottom] = p
            .map(|v| v.1)
            .into_iter()
            .fold([f32::INFINITY, f32::NEG_INFINITY], |[min, max], v| {
                [min.min(v), max.max(v)]
            });
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    fn around(p: Pt, side: f32) -> Self {
        let half = side * 0.5;
        Self {
            left: p.0 - half,
            top: p.1 - half,
            right: p.0 + half,
            bottom: p.1 + half,
        }
    }

    fn inset(self, n: f32) -> Self {
        Self {
            left: self.left + n,
            top: self.top + n,
            right: self.right - n,
            bottom: self.bottom - n,
        }
    }

    fn width(self) -> f32 {
        self.right - self.left
    }

    fn height(self) -> f32 {
        self.bottom - self.top
    }

    fn center(self) -> Pt {
        Pt(
            (self.left + self.right) * 0.5,
            (self.top + self.bottom) * 0.5,
        )
    }

    fn contains(self, p: Pt) -> bool {
        p.0 >= self.left && p.0 <= self.right && p.1 >= self.top && p.1 <= self.bottom
    }

    fn overlaps(self, other: Self) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.top < other.bottom
            && self.bottom > other.top
    }
}

pub(super) struct SelectionFrame {
    /// Upper-left, upper-right, lower-right, lower-left in layer-local order.
    pub corners: [Point<Pixels>; 4],
    /// The rotation knob is distinct from all four grips.
    pub rotate: Point<Pixels>,
    /// Global top-left of a TOOLBAR_WIDTH × TOOLBAR_HEIGHT toolbar.
    pub toolbar_anchor: Point<Pixels>,
    /// On a crowded canvas, render actions in the inspector or below the image.
    pub toolbar_fits: bool,
    clip: Rect,
    artwork: [Pt; 4],
    guide: [Pt; 4],
    rotation_stem: Pt,
    visible: bool,
}

impl SelectionFrame {
    /// Local bounds are signed pixel offsets from the compositor pivot.
    /// The exact clockwise transform always uses that pivot, including for
    /// asymmetric alpha bounds. Selection handles have no effect on artwork.
    pub(super) fn from_rect(
        center: Point<Pixels>,
        unclipped_local: Bounds<Pixels>,
        rotation_deg: f32,
        clip: Bounds<Pixels>,
    ) -> Self {
        let clip = Rect::from(clip);
        let local = Rect::from(unclipped_local);
        let p = Pt::from(center);
        let (sn, cs) = if rotation_deg.is_finite() {
            rotation_deg.rem_euclid(360.0).to_radians().sin_cos()
        } else {
            (0.0, 1.0)
        };
        let u = Pt(cs, sn);
        let v = Pt(-sn, cs);
        let midpoint = local.center();
        let artwork_center = p.add(u.mul(midpoint.0)).add(v.mul(midpoint.1));
        let (width, height) = (local.width(), local.height());
        let visible = clip.width() >= 86.0
            && clip.height() >= 86.0
            && width.is_finite()
            && height.is_finite()
            && width > 0.0
            && height > 0.0
            && artwork_center.0.is_finite()
            && artwork_center.1.is_finite();
        if !visible {
            let at = clip.center();
            return Self {
                corners: [at.screen(); 4],
                rotate: at.screen(),
                toolbar_anchor: at.screen(),
                toolbar_fits: false,
                clip,
                artwork: [at; 4],
                guide: [at; 4],
                rotation_stem: at,
                visible,
            };
        }

        let artwork = quad(artwork_center, u, v, width, height);
        let inner = clip.inset(CONTROL_INSET);
        let fitted = |limit| fit_quad(artwork_center, u, v, width, height, limit);
        let mut guide = fitted(inner);
        let mut marker = rotation_for(guide, inner);
        if marker.is_none() {
            // A full-bleed or heavily zoomed layer may leave no room outside
            // any edge. Reserve one stable strip without changing the artwork.
            guide = fitted(Rect {
                top: inner.top + STEM_LENGTH + 2.0,
                ..inner
            });
            marker = rotation_for(guide, inner);
        }
        let (stem, rotate) = marker.unwrap_or_else(|| {
            let area = Rect::of_quad(guide);
            let end = Pt(area.center().0, inner.top);
            let start = guide
                .into_iter()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or(area.center());
            (start, end)
        });
        let toolbar = toolbar_for(guide, rotate, clip);
        Self {
            corners: guide.map(Pt::screen),
            rotate: rotate.screen(),
            toolbar_anchor: toolbar.unwrap_or_else(|| clip.center()).screen(),
            toolbar_fits: toolbar.is_some(),
            clip,
            artwork,
            guide,
            rotation_stem: stem,
            visible,
        }
    }

    /// Hit only the painted area inside this canvas. Also accept the small guide
    /// proxy if it kept a clipped/tiny layer reachable.
    pub(super) fn contains(&self, p: Point<Pixels>) -> bool {
        let p = Pt::from(p);
        self.visible
            && self.clip.contains(p)
            && (in_convex_quad(p, self.artwork) || in_convex_quad(p, self.guide))
    }

    /// A fitted guide is only a proxy for a clipped or otherwise displaced photo.
    /// Do not present its four corners as actual edges of that photo.
    pub(super) fn compact_cover(&self, photo: bool) -> bool {
        photo
            && self.visible
            && self
                .artwork
                .iter()
                .zip(self.guide)
                .any(|(art, guide)| art.minus(guide).length() > 0.5)
    }

    pub(super) fn resize_grips(&self, compact_cover: bool) -> [Option<Point<Pixels>>; 4] {
        std::array::from_fn(|index| {
            (self.visible && (!compact_cover || index == 2)).then_some(self.corners[index])
        })
    }

    pub(super) fn paint(
        &self,
        window: &mut Window,
        theme: Theme,
        active: bool,
        compact_cover: bool,
    ) {
        if !self.visible {
            return;
        }

        // Always blue for selection, independent of FolderPainter's primary
        // accent. A neutral under-stroke keeps it legible over variable pixels.
        let (accent, keyline, paper, icon_ink) = if theme.dark {
            (0x4c8dff, 0x101827, 0xf6f9ff, 0x194d9f)
        } else {
            (0x1b63db, 0xf6f9ff, 0xffffff, 0x17458e)
        };
        let rotate = Pt::from(self.rotate);
        if !compact_cover {
            for (width, color) in [(3.4, keyline), (if active { 1.9 } else { 1.45 }, accent)] {
                let mut frame = PathBuilder::stroke(px(width)).dash_array(&[px(4.7), px(2.9)]);
                frame.add_polygon(&self.corners, true);
                if let Ok(path) = frame.build() {
                    window.paint_path(path, rgb(color));
                }
                let mut stem = PathBuilder::stroke(px(width));
                stem.move_to(self.rotation_stem.screen());
                stem.line_to(rotate.screen());
                if let Ok(path) = stem.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        }

        for corner in self.resize_grips(compact_cover).into_iter().flatten() {
            let at = Pt::from(corner);
            window.paint_quad(
                fill(centered(at, GRIP_SIDE + 3.0), rgb(keyline)).corner_radii(px(2.0)),
            );
            window.paint_quad(
                fill(centered(at, GRIP_SIDE), rgb(paper))
                    .corner_radii(px(1.15))
                    .border_widths(px(if active { 1.85 } else { 1.5 }))
                    .border_color(rgb(accent)),
            );
        }

        window.paint_quad(
            fill(centered(rotate, ROTATE_SIDE + 3.0), rgb(keyline))
                .corner_radii(px((ROTATE_SIDE + 3.0) * 0.5)),
        );
        window.paint_quad(
            fill(centered(rotate, ROTATE_SIDE), rgb(paper))
                .corner_radii(px(ROTATE_SIDE * 0.5))
                .border_widths(px(1.5))
                .border_color(rgb(accent)),
        );

        let mut arrow = PathBuilder::stroke(px(1.3));
        let tip = rotate.add(Pt(-1.2, -3.5));
        arrow.move_to(tip.screen());
        arrow.arc_to(
            point(px(3.7), px(3.7)),
            px(0.0),
            true,
            false,
            rotate.add(Pt(3.6, -0.9)).screen(),
        );
        arrow.move_to(tip.add(Pt(1.5, 2.0)).screen());
        arrow.line_to(tip.screen());
        arrow.line_to(tip.add(Pt(2.4, -0.4)).screen());
        if let Ok(path) = arrow.build() {
            window.paint_path(path, rgb(icon_ink));
        }
    }
}

fn centered(p: Pt, side: f32) -> Bounds<Pixels> {
    let half = side * 0.5;
    Bounds::new(
        point(px(p.0 - half), px(p.1 - half)),
        size(px(side), px(side)),
    )
}

fn quad(center: Pt, u: Pt, v: Pt, width: f32, height: f32) -> [Pt; 4] {
    let x = u.mul(width * 0.5);
    let y = v.mul(height * 0.5);
    [
        center.minus(x).minus(y),
        center.add(x).minus(y),
        center.add(x).add(y),
        center.minus(x).add(y),
    ]
}

fn fit_quad(center: Pt, u: Pt, v: Pt, w: f32, h: f32, limit: Rect) -> [Pt; 4] {
    // Blend toward the smallest operable square only when necessary. Keeps
    // ordinary sticker borders exact and extreme narrow zooms separable.
    let axis_sum = u.0.abs() + v.0.abs();
    let min_edge = MIN_FRAME_EDGE
        .min(limit.width() / axis_sum)
        .min(limit.height() / axis_sum)
        .max(1.0);
    let dw = (w - min_edge).max(0.0);
    let dh = (h - min_edge).max(0.0);
    let limit_ratio = |extent: f32, delta: f32| {
        if delta <= f32::EPSILON {
            1.0
        } else {
            ((extent - min_edge * axis_sum) / delta).clamp(0.0, 1.0)
        }
    };
    let fit = limit_ratio(limit.width(), u.0.abs() * dw + v.0.abs() * dh)
        .min(limit_ratio(limit.height(), u.1.abs() * dw + v.1.abs() * dh));
    let w = min_edge + dw * fit;
    let h = min_edge + dh * fit;
    let span_x = (u.0.abs() * w + v.0.abs() * h) * 0.5;
    let span_y = (u.1.abs() * w + v.1.abs() * h) * 0.5;
    let contain = |desired: f32, min: f32, max: f32, half: f32| {
        if max - min < half * 2.0 {
            (min + max) * 0.5
        } else {
            desired.max(min + half).min(max - half)
        }
    };
    let clamped = Pt(
        contain(center.0, limit.left, limit.right, span_x),
        contain(center.1, limit.top, limit.bottom, span_y),
    );
    quad(clamped, u, v, w, h)
}

fn in_convex_quad(p: Pt, corners: [Pt; 4]) -> bool {
    let mut inside = true;
    each_edge(corners, |a, b| {
        inside &= b.minus(a).cross(p.minus(a)) >= -0.01;
    });
    inside
}

fn each_edge(corners: [Pt; 4], mut visit: impl FnMut(Pt, Pt)) {
    for (i, a) in corners.into_iter().enumerate() {
        visit(a, corners[(i + 1) % 4]);
    }
}

fn rotation_for(guide: [Pt; 4], limit: Rect) -> Option<(Pt, Pt)> {
    // Top first, then bottom, right, left. The visible round knob does not
    // collapse onto a square corner when a layer is at the edge.
    for i in [0, 2, 1, 3] {
        let a = guide[i];
        let b = guide[(i + 1) % 4];
        let edge = b.minus(a);
        let outward = Pt(edge.1, -edge.0).mul(1.0 / edge.length());
        let middle = a.add(b).mul(0.5);
        let at = middle.add(outward.mul(STEM_LENGTH));
        let separated = guide.into_iter().all(|g| at.minus(g).length() >= 25.0);
        if limit.inset(-0.01).contains(at) && separated {
            return Some((middle, at));
        }
    }
    None
}

fn toolbar_for(guide: [Pt; 4], rotate: Pt, clip: Rect) -> Option<Pt> {
    let shape = Rect::of_quad(guide);
    let area = clip.inset(4.0);
    let knob = Rect::around(rotate, ROTATE_HIT_SIDE);
    let covered: [Rect; 4] = guide.map(|p| Rect::around(p, CORNER_HIT_SIDE));
    if area.width() < TOOLBAR_WIDTH || area.height() < TOOLBAR_HEIGHT {
        return None;
    }
    let center = shape.center();
    let x = (center.0 - TOOLBAR_WIDTH * 0.5).clamp(area.left, area.right - TOOLBAR_WIDTH);
    let y = (center.1 - TOOLBAR_HEIGHT * 0.5).clamp(area.top, area.bottom - TOOLBAR_HEIGHT);
    let gap = BAR_GAP + CORNER_HIT_SIDE * 0.5;
    let mut candidates = [
        Pt(x, shape.top - gap - TOOLBAR_HEIGHT),
        Pt(x, shape.bottom + gap),
        Pt(shape.right + gap, y),
        Pt(shape.left - gap - TOOLBAR_WIDTH, y),
    ];
    // Keep the toolbar close to the artwork, but leave room between its
    // clickable buttons and the separate rotation knob.
    if knob.top <= shape.top && knob.right > x && knob.left < x + TOOLBAR_WIDTH {
        candidates[0].1 = candidates[0].1.min(knob.top - KNOB_GAP - TOOLBAR_HEIGHT);
    }
    candidates.into_iter().find(|a| {
        let b = a.add(Pt(TOOLBAR_WIDTH, TOOLBAR_HEIGHT));
        let hit = Rect {
            left: a.0,
            top: a.1,
            right: b.0,
            bottom: b.1,
        };
        area.contains(*a)
            && area.contains(b)
            && !hit.overlaps(knob.inset(-KNOB_GAP))
            && covered.iter().all(|r| !r.overlaps(hit))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    fn verify_safe(frame: &SelectionFrame) {
        let clip = frame.clip.inset(2.9);
        assert!(frame.visible);
        let grips = frame.corners.map(Pt::from);
        let knob = Pt::from(frame.rotate);
        for (i, a) in grips.into_iter().enumerate() {
            let hit = Rect::around(a, CORNER_HIT_SIDE);
            assert!(clip.inset(-0.11).contains(Pt(hit.left, hit.top)));
            assert!(clip.inset(-0.11).contains(Pt(hit.right, hit.bottom)));
            for b in grips.into_iter().skip(i + 1) {
                assert!(a.minus(b).length() > GRIP_SIDE + 2.0);
            }
            assert!(a.minus(knob).length() >= 24.9);
        }
        assert!(clip.inset(ROTATE_HIT_SIDE * 0.5 - 0.11).contains(knob));
        if frame.toolbar_fits {
            let a = Pt::from(frame.toolbar_anchor);
            let b = a.add(Pt(TOOLBAR_WIDTH, TOOLBAR_HEIGHT));
            let bar = Rect {
                left: a.0,
                top: a.1,
                right: b.0,
                bottom: b.1,
            };
            assert!(clip.contains(a) && clip.contains(b));
            assert!(!bar.overlaps(Rect::around(knob, ROTATE_HIT_SIDE)));
            assert!(
                grips
                    .into_iter()
                    .all(|p| !bar.overlaps(Rect::around(p, CORNER_HIT_SIDE)))
            );
        }
    }

    #[test]
    fn ordinary_sticker_retains_aligned_box_and_four_grips() {
        let frame = SelectionFrame::from_rect(
            point(px(172.5), px(141.5)),
            bounds(-40.5, -40.5, 81.0, 81.0),
            0.0,
            bounds(17.0, 21.0, 227.0, 227.0),
        );
        assert_eq!(
            frame.corners.map(Pt::from),
            [
                Pt(132.0, 101.0),
                Pt(213.0, 101.0),
                Pt(213.0, 182.0),
                Pt(132.0, 182.0)
            ]
        );
        assert_eq!(Pt::from(frame.rotate), Pt(172.5, 77.0));
        assert_eq!(Pt::from(frame.toolbar_anchor), Pt(136.5, 21.0 + 4.0));
        assert!(frame.toolbar_fits);
        assert!(frame.contains(point(px(182.0), px(127.0))));
        assert!(!frame.contains(point(px(132.0), px(95.0))));
        verify_safe(&frame);
    }

    #[test]
    fn rotated_asymmetric_alpha_bounds_track_the_true_pivot() {
        let frame = SelectionFrame::from_rect(
            point(px(120.0), px(126.0)),
            bounds(-36.0, -40.0, 90.0, 56.0),
            90.0,
            bounds(0.0, 0.0, 248.0, 248.0),
        );
        let expected = [
            Pt(160.0, 90.0),
            Pt(160.0, 180.0),
            Pt(104.0, 180.0),
            Pt(104.0, 90.0),
        ];
        for (a, b) in frame.corners.map(Pt::from).into_iter().zip(expected) {
            assert!(a.minus(b).length() < 0.01);
        }
        assert!(frame.contains(point(px(129.0), px(122.0))));
        assert!(!frame.contains(point(px(166.0), px(122.0))));
        verify_safe(&frame);
    }

    #[test]
    fn diagonal_line_does_not_hit_entire_axis_aligned_box() {
        let frame = SelectionFrame::from_rect(
            point(px(120.0), px(120.0)),
            bounds(-58.0, -20.0, 116.0, 40.0),
            45.0,
            bounds(0.0, 0.0, 248.0, 248.0),
        );
        assert!(!frame.contains(point(px(71.0), px(166.0))));
        assert!(frame.contains(point(px(120.0), px(123.0))));
        verify_safe(&frame);
    }

    #[test]
    fn toolbar_moves_or_defers_rather_than_covering_controls() {
        let frame = SelectionFrame::from_rect(
            point(px(49.0), px(46.0)),
            bounds(-61.0, -61.0, 122.0, 122.0),
            0.0,
            bounds(0.0, 0.0, 98.0, 98.0),
        );
        assert!(!frame.toolbar_fits);
        verify_safe(&frame);
    }

    #[test]
    fn an_oversized_cover_uses_one_reachable_grip_instead_of_proxy_corners() {
        for rotation in [0.0, 45.0, 90.0, 220.0] {
            let frame = SelectionFrame::from_rect(
                point(px(110.0), px(110.0)),
                bounds(-220.0, -160.0, 440.0, 320.0),
                rotation,
                bounds(0.0, 0.0, 220.0, 220.0),
            );
            verify_safe(&frame);
            assert!(!frame.compact_cover(false));
            assert!(frame.compact_cover(true));
            assert_eq!(
                frame.resize_grips(true),
                [None, None, Some(frame.corners[2]), None]
            );
            assert_eq!(frame.resize_grips(false).into_iter().flatten().count(), 4);
            assert!(frame.contains(point(px(110.0), px(110.0))));
        }
    }

    #[test]
    fn a_fitting_cover_keeps_true_corners() {
        let frame = SelectionFrame::from_rect(
            point(px(115.0), px(115.0)),
            bounds(-50.0, -35.0, 100.0, 70.0),
            15.0,
            bounds(0.0, 0.0, 230.0, 230.0),
        );
        assert!(!frame.compact_cover(true));
        assert_eq!(frame.resize_grips(false).into_iter().flatten().count(), 4);
    }

    #[test]
    fn compact_and_large_canvases_keep_extreme_rotations_reachable() {
        for side in [86.0, 92.0, 98.0, 116.0, 204.0, 227.0, 248.0] {
            for turn in (-12..=12).map(|i| i as f32 * 15.0) {
                for (x, y, w, h) in [
                    (side * 0.5, side * 0.52, 7.0, 5.0),
                    (side * 0.83, side * 0.78, 114.0, 41.0),
                    (-125.0, 560.0, 1200.0, 6.0),
                    (side + 180.0, -185.0, 5.0, 920.0),
                    (side * 0.5, side * 0.54, 500.0, 550.0),
                ] {
                    let frame = SelectionFrame::from_rect(
                        point(px(x), px(y)),
                        bounds(-w * 0.5, -h * 0.36, w, h),
                        turn,
                        bounds(0.0, 0.0, side, side),
                    );
                    verify_safe(&frame);
                }
            }
        }
    }
    #[test]
    fn an_unusable_frame_is_not_a_pointer_target() {
        let p = point(px(20.0), px(20.0));
        let tiny = SelectionFrame::from_rect(
            p,
            bounds(-10.0, -10.0, 20.0, 20.0),
            0.0,
            bounds(0.0, 0.0, 40.0, 40.0),
        );
        let invalid = SelectionFrame::from_rect(
            p,
            bounds(f32::NAN, -10.0, 20.0, 20.0),
            0.0,
            bounds(0.0, 0.0, 204.0, 204.0),
        );
        for frame in [tiny, invalid] {
            assert!(!frame.visible);
            assert!(!frame.contains(p));
            assert!(!frame.toolbar_fits);
        }
    }
}
