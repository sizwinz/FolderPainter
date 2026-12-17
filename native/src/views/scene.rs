//! Original paper-cut horizon. Its fixed palette provides a stable field\n//! against which to judge small color changes.
//! The neutral center keeps the swatch readable; the curves are decorative
//! and are never composited into the saved folder image.
use super::*;
use gpui::{PathBuilder, linear_color_stop, linear_gradient};

pub(super) fn landscape(dark: bool) -> Div {
    let h = 208. / 360.;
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
                    let columns = (width / 20.) as i32;
                    for n in 1..columns {
                        for m in 1..(height * 0.48 / 20.) as i32 {
                            let a = (1. - (m as f32 * 20. / height) / 0.48).max(0.)
                                * if dark { 0.14 } else { 0.11 };
                            let color = if dark { rgb(0xddeae4) } else { rgb(0x295043) };
                            let origin =
                                point(b.left() + px(20. * n as f32), b.top() + px(20. * m as f32));
                            w.paint_quad(fill(
                                Bounds::new(origin, size(px(1.4), px(1.4))),
                                color.alpha(a),
                            ));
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
