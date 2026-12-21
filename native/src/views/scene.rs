//! Original paper-cut horizon reacting to the current folder hue.
//! The neutral center keeps the swatch readable; the curves are decorative
//! and are never composited into the saved folder image.
use super::*;
use gpui::{PathBuilder, linear_color_stop, linear_gradient};

fn scene_hue(hue: f32) -> f32 {
    if hue.is_finite() {
        hue.rem_euclid(360.) / 360.
    } else {
        208. / 360.
    }
}

pub(super) fn should_render_backdrop(
    compact: bool,
    painting: bool,
    browsing: bool,
    enabled: bool,
) -> bool {
    enabled && !compact && (painting || browsing)
}

pub(super) fn landscape(hue: f32, dark: bool) -> Div {
    let h = scene_hue(hue);
    let tint = move |offset: f32, sat: f32, light: f32, alpha: f32| {
        hsla((h + offset).rem_euclid(1.), sat, light, alpha)
    };
    let top = if dark { rgb(0x101919) } else { rgb(0xf6faf8) };
    let base = if dark { rgb(0x0c1212) } else { rgb(0xe9f2ee) };
    let mid = if dark {
        tint(-0.085, 0.35, 0.27, 1.)
    } else {
        tint(-0.075, 0.52, 0.82, 1.)
    };
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(linear_gradient(
            180.,
            linear_color_stop(top, 0.),
            linear_color_stop(mid, 0.66),
        ))
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, w, _| {
                    let pt = |x: f32, y: f32| {
                        point(b.left() + b.size.width * x, b.top() + b.size.height * y)
                    };
                    let width = f32::from(b.size.width);
                    let height = f32::from(b.size.height);
                    // Restrained halftone near the top, fading before the silhouette.
                    let spacing = 20_f32.max(width / 100.).max(height / 50.);
                    let columns = (width / spacing) as i32;
                    let dot = if dark { rgb(0xddeae4) } else { rgb(0x295043) };
                    for m in 1..(height * 0.48 / spacing) as i32 {
                        let y = spacing * m as f32;
                        let a = (1. - (y / height) / 0.48).max(0.) * if dark { 0.14 } else { 0.11 };
                        let color = dot.alpha(a);
                        for n in 1..columns {
                            let origin = point(b.left() + px(spacing * n as f32), b.top() + px(y));
                            w.paint_quad(fill(Bounds::new(origin, size(px(1.4), px(1.4))), color));
                        }
                    }
                    // Folded layers, indexed from the distant pale rim to the foreground.
                    let layers = [
                        (0.49, 0.14, 0.76, 0.41, 0.15, -0.12),
                        (0.29, 0.62, 0.62, 0.49, 0.43, 0.08),
                        (0.63, 0.22, 0.86, 0.46, 0.19, -0.09),
                        (0.40, 0.73, 0.54, 0.52, 0.46, 0.035),
                        (0.58, 0.42, 0.78, 0.51, 0.45, -0.07),
                        (0.51, 0.74, 0.84, 0.48, 0.50, 0.065),
                        (0.70, 0.43, 0.81, 0.70, 0.61, -0.10),
                    ];
                    for (i, &(left, a, c, right, bend, offset)) in layers.iter().enumerate() {
                        let mut shape = PathBuilder::fill();
                        shape.move_to(pt(0., left));
                        shape.cubic_bezier_to(pt(1., right), pt(bend, a), pt(0.62, c));
                        shape.line_to(pt(1., 1.));
                        shape.line_to(pt(0., 1.));
                        shape.close();
                        let depth = i as f32 / layers.len() as f32;
                        let light = if dark {
                            0.43 - 0.23 * depth
                        } else {
                            0.77 - 0.12 * depth
                        };
                        let shade = if dark {
                            0.22 - 0.13 * depth
                        } else {
                            0.93 - 0.09 * depth
                        };
                        if let Ok(path) = shape.build() {
                            w.paint_path(
                                path,
                                linear_gradient(
                                    if i % 2 == 0 { 139. } else { 216. },
                                    linear_color_stop(tint(offset, 0.47, light, 0.87), 0.),
                                    linear_color_stop(tint(0., 0.35, shade, 0.91), 0.62),
                                ),
                            );
                        }
                    }
                    let fade = linear_gradient(
                        180.,
                        linear_color_stop(base.alpha(0.), 0.),
                        linear_color_stop(base, 0.79),
                    );
                    w.paint_quad(fill(
                        Bounds::new(pt(0., 0.54), size(b.size.width, b.size.height * 0.46)),
                        fade,
                    ));
                },
            )
            .size_full(),
        )
}

#[cfg(test)]
mod tests {
    use super::{scene_hue, should_render_backdrop};
    use folderpainter_core::storage::library::LibrarySettings;

    #[test]
    fn backdrop_tracks_hue_and_wraps_without_invalid_colors() {
        assert_ne!(scene_hue(40.), scene_hue(220.));
        assert_eq!(scene_hue(360.), scene_hue(0.));
        assert_eq!(scene_hue(-5.), scene_hue(355.));
        assert_eq!(scene_hue(f32::NAN), scene_hue(208.));
    }

    #[test]
    fn backdrop_defaults_off_and_respects_layout_and_setting() {
        let settings = LibrarySettings::default();
        assert!(!settings.show_preview_backdrop);
        assert!(!should_render_backdrop(false, true, false, false));
        assert!(should_render_backdrop(false, true, false, true));
        assert!(should_render_backdrop(false, false, true, true));
        assert!(!should_render_backdrop(true, true, false, true));
        assert!(!should_render_backdrop(false, false, false, true));
    }
}
