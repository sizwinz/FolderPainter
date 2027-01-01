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
    row()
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
