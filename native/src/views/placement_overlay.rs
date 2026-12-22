//! Direct layer selection, moves and rotation on the GPUI workbench.
use super::placement_hold::{
    CORNER_HIT_SIDE, ROTATE_HIT_SIDE, SelectionFrame, TOOLBAR_HEIGHT, TOOLBAR_WIDTH,
};
use super::*;
use crate::layer_assets::Guide;
use crate::placement::Handle;
use crate::placement_ctl::{CanvasPress, to_canvas};
use gpui::{CursorStyle, DispatchPhase, Hitbox, HitboxBehavior, MouseUpEvent, Point};

fn frame(guide: Guide, clip: Bounds<Pixels>) -> SelectionFrame {
    let (center, local) = guide.screen(clip);
    SelectionFrame::from_rect(center, local, guide.degrees, clip)
}

fn centered(at: Point<Pixels>, side: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(at.x - px(side / 2.), at.y - px(side / 2.)),
        size(px(side), px(side)),
    )
}

fn distance(p: Point<Pixels>, q: Point<Pixels>) -> f32 {
    f32::from(p.x - q.x).hypot(f32::from(p.y - q.y))
}

fn inside(p: Point<Pixels>, at: Point<Pixels>, side: f32) -> bool {
    f32::from(p.x - at.x).abs() <= side * 0.5 && f32::from(p.y - at.y).abs() <= side * 0.5
}

struct SceneHit {
    outer: Hitbox,
    active: Option<(Layer, SelectionFrame, Hitbox, [Option<Hitbox>; 4])>,
}

impl Studio {
    pub(super) fn placement_overlay(&self, cx: &Context<Self>, side: f32) -> Stateful<Div> {
        let theme = self.theme;
        let weak = cx.weak_entity();
        let active = self.active_guide(cx);
        let drag = self.canvas_drag.is_some();
        let stickers = self.sticker_guides();
        let local_frame = active.map(|(_, guide)| {
            frame(
                guide,
                Bounds::new(point(px(0.), px(0.)), size(px(side), px(side))),
            )
        });
        let toolbar = local_frame
            .as_ref()
            .filter(|f| f.toolbar_fits && !drag)
            .and_then(|f| {
                active
                    .filter(|(layer, _)| *layer != Layer::Photo)
                    .map(|(layer, _)| (f.toolbar_anchor, layer))
            });
        let surface = canvas(
            move |bounds, w, _| {
                let outer = w.insert_hitbox(bounds, HitboxBehavior::Normal);
                let active = active.map(|(layer, guide)| {
                    let frame = frame(guide, bounds);
                    let rotate = w.insert_hitbox(
                        centered(frame.rotate, ROTATE_HIT_SIDE),
                        HitboxBehavior::Normal,
                    );
                    let corners = frame
                        .resize_grips(frame.compact_cover(layer == Layer::Photo))
                        .map(|grip| {
                            grip.map(|p| {
                                w.insert_hitbox(
                                    centered(p, CORNER_HIT_SIDE),
                                    HitboxBehavior::Normal,
                                )
                            })
                        });
                    (layer, frame, rotate, corners)
                });
                SceneHit { outer, active }
            },
            move |b, hit, w, _| {
                if let Some((layer, guide, rotate, corners)) = &hit.active {
                    w.set_cursor_style(
                        if drag {
                            CursorStyle::ClosedHand
                        } else {
                            CursorStyle::OpenHand
                        },
                        &hit.outer,
                    );
                    for (i, corner) in corners.iter().enumerate() {
                        let Some(corner) = corner else {
                            continue;
                        };
                        let cursor = if i % 2 == 0 {
                            CursorStyle::ResizeUpLeftDownRight
                        } else {
                            CursorStyle::ResizeUpRightDownLeft
                        };
                        w.set_cursor_style(cursor, corner);
                    }
                    w.set_cursor_style(CursorStyle::Crosshair, rotate);
                    guide.paint(w, theme, drag, guide.compact_cover(*layer == Layer::Photo));
                } else {
                    w.set_cursor_style(CursorStyle::PointingHand, &hit.outer);
                }
                let down = weak.clone();
                let hitbox = hit.outer;
                let active = hit.active.map(|(layer, guide, _, _)| (layer, guide));
                let stickers = stickers.clone();
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if !phase.bubble() || e.button != MouseButton::Left || !hitbox.is_hovered(w) {
                        return;
                    }
                    let point = e.position;
                    let selected_grip = active.as_ref().and_then(|(layer, guide)| {
                        if inside(point, guide.rotate, ROTATE_HIT_SIDE) {
                            return Some((*layer, Handle::Rotate));
                        }
                        guide
                            .resize_grips(guide.compact_cover(*layer == Layer::Photo))
                            .into_iter()
                            .flatten()
                            .filter(|at| inside(point, *at, CORNER_HIT_SIDE))
                            .min_by(|a, b| distance(point, *a).total_cmp(&distance(point, *b)))
                            .map(|_| (*layer, Handle::Scale))
                    });
                    let selected_sticker = stickers
                        .iter()
                        .rev()
                        .find(|(_, guide)| guide.hit(to_canvas(b, point)))
                        .map(|(index, _)| *index);
                    let pressed = down
                        .update(cx, |s, cx| {
                            let (layer, handle) = if let Some(grip) = selected_grip {
                                grip
                            } else if let Some((layer, guide)) = &active
                                && *layer != Layer::Sticker
                                && guide.contains(point)
                            {
                                (*layer, Handle::Move)
                            } else if let Some(index) = selected_sticker {
                                if !s.select_sticker(index, cx) {
                                    return false;
                                }
                                (Layer::Sticker, Handle::Move)
                            } else if let Some((layer, guide)) = &active
                                && guide.contains(point)
                            {
                                (*layer, Handle::Move)
                            } else {
                                return false;
                            };
                            s.start_canvas_drag(
                                CanvasPress {
                                    layer,
                                    handle,
                                    bounds: b,
                                    position: point,
                                },
                                w,
                                cx,
                            )
                        })
                        .unwrap_or(false);
                    if pressed {
                        w.capture_pointer(hitbox.id);
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                });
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
            },
        )
        .size_full();
        div()
            .id("layer-placement")
            .absolute().inset_0()
            .role(Role::Group)
            .aria_label("Arrange layer on preview")
            .aria_description("Click the artwork to select. Drag to move. The square handle resizes; the round handle rotates. Arrows move. Plus and minus resize. Q and E rotate. Escape cancels a drag.")
            .track_focus(&self.placement_focus)
            .tab_index(0)
            .rounded(px(13.))
            .focus_visible(move|s|s.border_2().border_color(rgb(theme.focus)))
            .on_key_down(cx.listener(|this,event:&KeyDownEvent,w,cx|{
                if event.keystroke.key == "delete" && this.arrange_layer(cx).is_some()
                    && !event.keystroke.modifiers.alt && !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform {
                    this.remove_editor_layer(this.layer,cx);
                    this.placement_focus.focus(w,cx);
                    cx.stop_propagation();
                } else if this.arrange_from_key(event,cx) {
                    cx.stop_propagation();
                }
            }))
            .child(surface)
            .when_some(toolbar, |e,(anchor, layer)| e.child(self.layer_toolbar(anchor, layer, cx)))
    }

    fn layer_toolbar(&self, at: Point<Pixels>, layer: Layer, cx: &Context<Self>) -> Stateful<Div> {
        let (edit_label, edit_icon, edit) = match layer {
            Layer::Photo => unreachable!("photo actions live in the inspector"),
            Layer::Sticker => (
                "Replace selected sticker",
                Glyph::Folder,
                Cmd::Pick(Pick::ReplaceSticker(
                    self.active_sticker.unwrap_or_default(),
                )),
            ),
            Layer::Label => ("Edit text label", Glyph::Label, Cmd::FocusLabel),
            Layer::Color => unreachable!("the base is not an editable overlay"),
        };
        let (remove_label, remove) = match layer {
            Layer::Photo => unreachable!("photo actions live in the inspector"),
            Layer::Sticker => ("Remove selected sticker", Cmd::RemoveSticker),
            Layer::Label => ("Remove text label", Cmd::RemoveLabel),
            Layer::Color => unreachable!("the base is not an editable overlay"),
        };
        let t = self.theme;
        let tools = row()
            .gap(px(1.))
            .p(px(1.))
            .absolute()
            .top(at.y)
            .left(at.x)
            .w(px(TOOLBAR_WIDTH))
            .h(px(TOOLBAR_HEIGHT))
            .bg(rgb(if t.dark { 0x161c24 } else { 0xf6f8fc }))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(t.edge))
            .child(
                self.icon_button(cx, "edit-canvas-layer", edit_label, edit_icon, edit, true)
                    .bg(rgb(if t.dark { 0x28476d } else { 0xcce1ff })),
            )
            .child(self.icon_button(
                cx,
                "remove-canvas-layer",
                remove_label,
                Glyph::Trash,
                remove,
                true,
            ));
        tools
            .id("canvas-layer-actions")
            .role(Role::Toolbar)
            .aria_label("Selected layer actions")
            .occlude()
    }

    pub(super) fn placement_help(&self, cx: &Context<Self>) -> Div {
        row()
            .w_full()
            .min_w_0()
            .px(px(6.))
            .justify_center()
            .flex_wrap()
            .gap(px(6.))
            .child(
                self.hint("Drag to move · Square handle resizes · Round handle rotates")
                    .flex_1()
                    .min_w_0()
                    .whitespace_normal()
                    .text_center()
                    .text_size(px(12.)),
            )
            .when(self.can_undo_placement(), |e| {
                e.child(
                    self.button(
                        cx,
                        "undo-placement",
                        "Undo placement",
                        Cmd::UndoPlacement,
                        Style::Ghost,
                        true,
                    )
                    .h(px(27.)),
                )
            })
            .when(self.can_undo_remove(cx), |e| {
                e.child(
                    self.button(
                        cx,
                        "undo-remove",
                        "Undo removal",
                        Cmd::UndoRemove,
                        Style::Ghost,
                        true,
                    )
                    .h(px(27.)),
                )
            })
    }
}
