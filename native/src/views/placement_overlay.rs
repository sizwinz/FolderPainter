//! Mouse/touchpad and keyboard controls for the large Create preview.
use super::*;
use crate::placement::{Handle, Placement, guide_point};
use crate::placement_ctl::CanvasPress;
use gpui::{CursorStyle, DispatchPhase, Hitbox, HitboxBehavior, MouseUpEvent, Point};

const HANDLES: [Handle; 3] = [Handle::Move, Handle::Scale, Handle::Rotate];

fn screen_center(b: Bounds<Pixels>, layer: Layer, p: Placement, handle: Handle) -> Point<Pixels> {
    let [x, y] = guide_point(layer, p, handle, f32::from(b.size.width));
    point(b.left() + px(x), b.top() + px(y))
}

fn handle_bounds(p: Point<Pixels>, side: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(p.x - px(side / 2.), p.y - px(side / 2.)),
        size(px(side), px(side)),
    )
}

fn broad_move_area(b: Bounds<Pixels>, layer: Layer, p: Placement) -> Bounds<Pixels> {
    let at = screen_center(b, layer, p, Handle::Move);
    let w = f32::from(b.size.width) * if layer == Layer::Photo { 0.72 } else { 0.52 };
    let h = f32::from(b.size.height) * if layer == Layer::Label { 0.22 } else { 0.47 };
    Bounds::new(
        point(at.x - px(w / 2.), at.y - px(h / 2.)),
        size(px(w), px(h)),
    )
}

impl Studio {
    pub(super) fn placement_overlay(
        &self,
        cx: &Context<Self>,
        layer: Layer,
        placement: Placement,
    ) -> Stateful<Div> {
        let theme = self.theme;
        let weak = cx.weak_entity();
        let drag = self.canvas_drag.is_some();
        let cross = move |bounds: Bounds<Pixels>, w: &mut Window, _: &mut gpui::App| {
            let outer = w.insert_hitbox(bounds, HitboxBehavior::Normal);
            let move_area = w.insert_hitbox(
                broad_move_area(bounds, layer, placement),
                HitboxBehavior::Normal,
            );
            let hits = HANDLES.map(|handle| {
                w.insert_hitbox(
                    handle_bounds(screen_center(bounds, layer, placement, handle), 27.),
                    HitboxBehavior::Normal,
                )
            });
            (outer, move_area, hits)
        };
        let overlay = canvas(
            cross,
            move |b, (outer, move_area, hits): (Hitbox, Hitbox, [Hitbox; 3]), w, cx| {
                let [move_hit, scale_hit, rotate_hit] = hits;
                w.set_cursor_style(
                    if drag {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    },
                    &move_area,
                );
                w.set_cursor_style(CursorStyle::OpenHand, &move_hit);
                w.set_cursor_style(CursorStyle::ResizeUpLeftDownRight, &scale_hit);
                w.set_cursor_style(CursorStyle::Crosshair, &rotate_hit);
                let [center, scale, rotate] =
                    HANDLES.map(|k| screen_center(b, layer, placement, k));
                w.paint_quad(fill(
                    Bounds::new(
                        point(center.x - px(0.5), rotate.y),
                        size(px(1.), center.y - rotate.y),
                    ),
                    rgb(theme.primary),
                ));
                for (i, at) in [center, scale, rotate].into_iter().enumerate() {
                    let selected = drag || [&move_hit, &scale_hit, &rotate_hit][i].is_hovered(w);
                    let radius = if i == 0 { 11. } else { 9. };
                    w.paint_quad(
                        fill(handle_bounds(at, radius * 2. + 3.), rgb(0x182b26))
                            .corner_radii(px(if i == 1 { 5. } else { 12. })),
                    );
                    w.paint_quad(
                        fill(
                            handle_bounds(at, radius * 2.),
                            rgb(if selected { theme.primary } else { theme.panel }),
                        )
                        .corner_radii(px(if i == 1 { 4. } else { 11. }))
                        .border_widths(px(1.5))
                        .border_color(rgb(theme.accent)),
                    );
                    let ink = rgb(if selected {
                        theme.primary_text
                    } else {
                        theme.ink
                    });
                    // Distinct center + directional marks remain visible over
                    // both dark photos and white labels without tinting pixels.
                    match i {
                        0 => {
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(at.x - px(4.), at.y - px(0.7)),
                                    size(px(8.), px(1.4)),
                                ),
                                ink,
                            ));
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(at.x - px(0.7), at.y - px(4.)),
                                    size(px(1.4), px(8.)),
                                ),
                                ink,
                            ));
                        }
                        1 => {
                            w.paint_quad(fill(
                                Bounds::new(point(at.x, at.y + px(2.5)), size(px(4.), px(1.3))),
                                ink,
                            ));
                            w.paint_quad(fill(
                                Bounds::new(point(at.x + px(2.5), at.y), size(px(1.3), px(4.))),
                                ink,
                            ));
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(at.x - px(4.), at.y - px(4.)),
                                    size(px(4.), px(1.3)),
                                ),
                                ink,
                            ));
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(at.x - px(4.), at.y - px(4.)),
                                    size(px(1.3), px(4.)),
                                ),
                                ink,
                            ));
                        }
                        _ => w.paint_quad(
                            fill(handle_bounds(at, 7.), gpui::transparent_black())
                                .corner_radii(px(4.))
                                .border_widths(px(1.4))
                                .border_color(ink),
                        ),
                    }
                }
                let focus = weak.clone();
                let down_target = outer.clone();
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if !phase.bubble()
                        || e.button != MouseButton::Left
                        || !down_target.is_hovered(w)
                    {
                        return;
                    }
                    let handle = if rotate_hit.is_hovered(w) {
                        Handle::Rotate
                    } else if scale_hit.is_hovered(w) {
                        Handle::Scale
                    } else if move_hit.is_hovered(w) || move_area.is_hovered(w) {
                        Handle::Move
                    } else {
                        return;
                    };
                    if focus
                        .update(cx, |s, cx| {
                            s.start_canvas_drag(
                                CanvasPress {
                                    layer,
                                    handle,
                                    bounds: b,
                                    position: e.position,
                                },
                                w,
                                cx,
                            )
                        })
                        .unwrap_or(false)
                    {
                        w.capture_pointer(down_target.id);
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                });
                // Listening at the window level, not the current hover region,
                // preserves the gesture during rerenders and outside the image.
                let motion = weak.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let consumed = motion
                        .update(cx, |s, cx| {
                            if s.canvas_drag.is_none() {
                                return false;
                            }
                            if e.dragging() {
                                s.update_canvas_drag(e.position, e.modifiers.shift, cx);
                            } else {
                                s.finish_canvas_drag(false, w, cx);
                            }
                            true
                        })
                        .unwrap_or(false);
                    if consumed {
                        cx.stop_propagation();
                    }
                });
                let release = weak.clone();
                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                    if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                        return;
                    }
                    let consumed = release
                        .update(cx, |s, cx| {
                            if s.canvas_drag.is_none() {
                                return false;
                            }
                            s.update_canvas_drag(e.position, e.modifiers.shift, cx);
                            s.finish_canvas_drag(false, w, cx);
                            true
                        })
                        .unwrap_or(false);
                    if consumed {
                        cx.stop_propagation();
                    }
                });
                let _ = cx;
            },
        )
        .size_full();
        div()
            .id("layer-placement")
            .absolute().inset_0()
            .role(Role::Group)
            .aria_label("Arrange layer on preview")
            .aria_description("Arrow keys move the layer. Plus and minus resize it. Q and E rotate. Shift moves faster. Escape cancels a drag.")
            .track_focus(&self.placement_focus)
            .tab_index(0)
            .rounded(px(10.))
            .focus_visible(move|s|s.border_1().border_color(rgb(theme.focus)))
            .on_key_down(cx.listener(|this,event:&KeyDownEvent,_,cx|{
                if this.arrange_from_key(event,cx) {cx.stop_propagation();}
            }))
            .child(overlay)
    }

    pub(super) fn placement_help(&self, cx: &Context<Self>) -> Div {
        row()
            .justify_center()
            .flex_wrap()
            .gap(px(6.))
            .child(
                self.hint("Drag to move · Top to rotate · Corner to resize")
                    .text_size(px(12.)),
            )
            .child(
                self.button(
                    cx,
                    "undo-placement",
                    "Undo placement",
                    Cmd::UndoPlacement,
                    Style::Ghost,
                    self.placement_undo.is_some_and(|(l, _)| l == self.layer),
                )
                .h(px(24.)),
            )
    }
}
