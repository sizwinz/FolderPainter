//! One scroll owner per results grid. The adjacent scrollbar reads the same
//! handle as the list, after layout, so resize, wheel and keyboard stay in sync.
use super::*;
use gpui::{CursorStyle, HitboxBehavior, MouseUpEvent, ScrollHandle};

mod geometry;
use geometry::Rail;
const GUTTER: f32 = crate::layout::SCROLLBAR_WIDTH;

fn scroll_to(handle: &ScrollHandle, offset: f32, window: &mut Window) {
    let limit = f32::from(handle.max_offset().y).max(0.);
    let point = point(handle.offset().x, px(-offset.clamp(0., limit)));
    if point != handle.offset() {
        handle.set_offset(point);
        window.refresh();
    }
}

fn scrollbar_rail(handle: ScrollHandle, id: &'static str, theme: Theme) -> Stateful<Div> {
    let for_paint = handle.clone();
    let rail = canvas(
        move |b, w, cx| {
            // Stored by element ID across paints, not globally on the studio.
            let drag = w.use_keyed_state(id, cx, |_, _| Cell::new(None::<f32>));
            (w.insert_hitbox(b, HitboxBehavior::Normal), drag)
        },
        move |b, (hit, drag), w, cx| {
            let length = f32::from(b.size.height);
            let scroll = -f32::from(for_paint.offset().y);
            let Some(metrics) = Rail::new(
                length,
                f32::from(for_paint.bounds().size.height),
                f32::from(for_paint.max_offset().y),
                scroll,
            ) else {
                return;
            };
            let mid = b.left() + b.size.width * 0.5;
            // Track is intentionally always painted whenever there is overflow,
            // even if no mouse is hovering. The whole gutter accepts pointer input.
            let rect = |y: f32, width: f32, height: f32| {
                Bounds::new(
                    point(mid - px(width / 2.), b.top() + px(y)),
                    size(px(width), px(height)),
                )
            };
            w.paint_quad(fill(rect(0., 8., length), rgb(theme.soft)).corner_radii(px(4.)));
            let engaged = drag.read(cx).get().is_some() || hit.is_hovered(w);
            w.paint_quad(
                fill(
                    rect(metrics.start, 8., metrics.thumb),
                    rgb(if engaged { theme.accent } else { theme.dim }),
                )
                .corner_radii(px(4.)),
            );
            w.set_cursor_style(CursorStyle::PointingHand, &hit);

            let moving = drag.clone();
            let down_handle = for_paint.clone();
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if !phase.bubble() || e.button != MouseButton::Left || !hit.is_hovered(w) {
                    return;
                }
                let y = f32::from(e.position.y - b.top());
                if (metrics.start..=metrics.start + metrics.thumb).contains(&y) {
                    moving.read(cx).set(Some(y - metrics.start));
                    w.capture_pointer(hit.id);
                } else {
                    scroll_to(&down_handle, metrics.page_to(y, scroll), w);
                }
                w.prevent_default();
                cx.stop_propagation();
            });
            let moving = drag.clone();
            let move_handle = for_paint.clone();
            w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                if !phase.capture() {
                    return;
                }
                let Some(grab) = moving.read(cx).get() else {
                    return;
                };
                if e.pressed_button == Some(MouseButton::Left) {
                    scroll_to(
                        &move_handle,
                        metrics.drag_to(f32::from(e.position.y - b.top()), grab),
                        w,
                    );
                } else {
                    moving.read(cx).set(None);
                    w.release_pointer();
                }
                cx.stop_propagation();
            });
            w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                if phase.capture()
                    && e.button == MouseButton::Left
                    && drag.read(cx).replace(None).is_some()
                {
                    w.release_pointer();
                    w.refresh();
                    cx.stop_propagation();
                }
            });
        },
    )
    .size_full();
    div()
        .id(id)
        .w(px(GUTTER))
        .flex_none()
        .on_scroll(move |e, w, cx| {
            let y = e.delta.pixel_delta(w.line_height()).y;
            scroll_to(&handle, -f32::from(handle.offset().y + y), w);
            cx.stop_propagation();
        })
        .child(rail)
}

pub(super) fn viewport(
    list: impl IntoElement,
    handle: ScrollHandle,
    id: &'static str,
    theme: Theme,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_stretch()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .gap(px(0.))
        .child(list)
        .child(scrollbar_rail(handle, id, theme).h_full())
}

pub(super) fn bounded_viewport(
    content: impl IntoElement,
    handle: ScrollHandle,
    id: &'static str,
    min_width: f32,
    max_height: f32,
    theme: Theme,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_stretch()
        .flex_1()
        .min_w(px(min_width))
        .max_h(px(max_height))
        .overflow_hidden()
        .gap(px(0.))
        .child(content)
        .child(scrollbar_rail(handle, id, theme))
}

pub(super) fn capped_viewport(
    content: impl IntoElement,
    handle: ScrollHandle,
    id: &'static str,
    max_height: gpui::Length,
    theme: Theme,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_stretch()
        .flex_none()
        .w_full()
        .max_h(max_height)
        .overflow_hidden()
        .gap(px(0.))
        .child(content)
        .child(scrollbar_rail(handle, id, theme))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_view_vertical_scroller_has_a_tracked_scrollbar_handle() {
        let views_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/views");
        let mut files = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/views.rs")];
        for entry in std::fs::read_dir(views_dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("rs")
                && path.file_name().and_then(|n| n.to_str()) != Some("grid_scrollbar.rs")
            {
                files.push(path);
            }
        }
        let mut missing = Vec::new();
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if line.contains(".overflow_y_scroll()") {
                    let end = (i + 3).min(lines.len());
                    let start = i.saturating_sub(2);
                    if !lines[start..end]
                        .iter()
                        .any(|l| l.contains(".track_scroll("))
                    {
                        missing.push(format!(
                            "{}:{}",
                            path.file_name().unwrap().to_string_lossy(),
                            i + 1
                        ));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "overflow_y_scroll() without track_scroll() / scrollbar rail: {missing:?}"
        );
    }

    #[test]
    fn scrollbar_viewports_stretch_vertically_and_avoid_nested_max_h() {
        let self_src = include_str!("grid_scrollbar.rs");
        let viewport_fn = self_src
            .split("pub(super) fn viewport(")
            .nth(1)
            .and_then(|s| s.split("pub(super) fn bounded_viewport(").next())
            .unwrap();
        assert!(
            viewport_fn.contains(".items_stretch()")
                && viewport_fn.lines().all(|l| l.trim() != "row()"),
            "viewport() must use items_stretch() instead of row() (which centers vertically)"
        );

        let views_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/views");
        let mut nested = Vec::new();
        for entry in std::fs::read_dir(views_dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs")
                || path.file_name().and_then(|n| n.to_str()) == Some("grid_scrollbar.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if line.contains("grid_scrollbar::capped_viewport(")
                    || line.contains("grid_scrollbar::bounded_viewport(")
                {
                    let end = (i + 10).min(lines.len());
                    if lines[i + 1..end].iter().any(|l| l.contains(".max_h(")) {
                        nested.push(format!(
                            "{}:{}",
                            path.file_name().unwrap().to_string_lossy(),
                            i + 1
                        ));
                    }
                }
            }
        }
        assert!(
            nested.is_empty(),
            "nested .max_h() inside capped_viewport()/bounded_viewport() clamps inner content twice: {nested:?}"
        );
    }
}
