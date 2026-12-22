//! Controller state for one reversible, in-memory placement gesture.
use super::*;
use crate::placement::{Gesture, Handle, ICON_SIZE, Placement};
use gpui::{KeyDownEvent, Point};

#[derive(Clone, Copy)]
pub(super) struct CanvasDrag {
    gesture: Gesture,
    sticker: Option<usize>,
    bounds: Bounds<Pixels>,
}

pub(super) struct CanvasPress {
    pub layer: Layer,
    pub handle: Handle,
    pub bounds: Bounds<Pixels>,
    pub position: Point<Pixels>,
}

pub(super) fn to_canvas(bounds: Bounds<Pixels>, position: Point<Pixels>) -> [f32; 2] {
    let relative = position - bounds.origin;
    [
        f32::from(relative.x) * ICON_SIZE / f32::from(bounds.size.width).max(1.),
        f32::from(relative.y) * ICON_SIZE / f32::from(bounds.size.height).max(1.),
    ]
}

impl Studio {
    pub(super) fn arrange_layer(&self, cx: &Context<Self>) -> Option<(Layer, Placement)> {
        if !self.guidable_canvas() {
            return None;
        }
        // Use the exact visible layer, never apply an edit to the last tool
        // merely because its asset remained in memory.
        let visible = match self.layer {
            Layer::Photo => self.design.show_cover && self.design.custom_cover_data_url.is_some(),
            Layer::Sticker => self.design.show_sticker && self.sticker().is_some(),
            Layer::Label => {
                self.design.show_text
                    && (self.design.text_overlay_data_url.is_some()
                        || !self.badge.read(cx).value().trim().is_empty())
            }
            Layer::Color => false,
        };
        if !visible {
            return None;
        }
        self.active_placement(self.layer).map(|p| (self.layer, p))
    }

    pub(super) fn start_canvas_drag(
        &mut self,
        press: CanvasPress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let CanvasPress {
            layer,
            handle,
            bounds,
            position,
        } = press;
        if self.busy.is_some() || self.canvas_drag.is_some() || self.placement_edit.is_some() {
            return false;
        }
        let Some((selected, placement)) = self.arrange_layer(cx) else {
            return false;
        };
        if layer != selected {
            return false;
        }
        self.slider = None;
        self.design_history
            .begin_gesture(self.capture_design_snapshot(cx));
        self.canvas_drag = Some(CanvasDrag {
            gesture: Gesture::new(layer, handle, placement, to_canvas(bounds, position)),
            sticker: self.placement_sticker(layer),
            bounds,
        });
        self.placement_focus.focus(window, cx);
        cx.notify();
        true
    }

    pub(super) fn update_canvas_drag(
        &mut self,
        position: Point<Pixels>,
        snap: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.canvas_drag else {
            return;
        };
        let next = drag
            .gesture
            .evaluate(to_canvas(drag.bounds, position), snap);
        if self.busy.is_none()
            && self.layer == drag.gesture.layer
            && drag.sticker == self.placement_sticker(self.layer)
        {
            self.write_placement(drag.gesture.layer, next, false, cx);
        }
    }

    pub(super) fn finish_canvas_drag(
        &mut self,
        cancel: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(drag) = self.canvas_drag.take() {
            window.release_pointer();
            let g = drag.gesture;
            if drag.sticker != self.placement_sticker(g.layer) {
                cx.notify();
                return;
            }
            if cancel {
                self.write_placement(g.layer, g.start, false, cx);
                self.design_history
                    .commit_gesture(&self.capture_design_snapshot(cx));
            } else if self.active_placement(g.layer) != Some(g.start) {
                self.placement_undo = Some((g.layer, drag.sticker, g.start));
                self.design_history
                    .commit_gesture(&self.capture_design_snapshot(cx));
            } else {
                self.design_history
                    .commit_gesture(&self.capture_design_snapshot(cx));
            }
            cx.notify();
        }
    }

    pub(super) fn write_placement(
        &mut self,
        layer: Layer,
        changed: Placement,
        remember: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(previous) = self.active_placement(layer) else {
            return;
        };
        if previous == changed {
            return;
        }
        if remember {
            self.placement_undo = Some((layer, self.placement_sticker(layer), previous));
        }
        if layer == Layer::Sticker {
            if let Some(sticker) = self.sticker_mut() {
                changed.write_sticker(sticker);
            }
        } else {
            changed.write(layer, &mut self.design);
        }
        self.request_preview(Source::Draft, Mode::Adjust, cx);
    }

    pub(super) fn placement_sticker(&self, layer: Layer) -> Option<usize> {
        if layer == Layer::Sticker {
            self.active_sticker
        } else {
            None
        }
    }

    pub(super) fn can_undo_placement(&self) -> bool {
        self.placement_undo.is_some_and(|(layer, sticker, _)| {
            layer == self.layer && sticker == self.placement_sticker(layer)
        })
    }

    pub(super) fn placement_undo(&mut self, cx: &mut Context<Self>) {
        if self.can_undo_placement()
            && let Some((layer, _, previous)) = self.placement_undo.take()
        {
            self.write_placement(layer, previous, false, cx);
        }
    }

    pub(super) fn arrange_from_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.busy.is_some() || self.canvas_drag.is_some() || self.placement_edit.is_some() {
            return false;
        }
        let Some((layer, current)) = self.arrange_layer(cx) else {
            return false;
        };
        let keys = event.keystroke.modifiers;
        if keys.control || keys.platform || keys.alt {
            return false;
        }
        let step = if keys.shift { 10. } else { 1. };
        let degrees = if keys.shift { 15. } else { 1. };
        let ratio = if keys.shift { 1.10 } else { 1.02 };
        let next = match event.keystroke.key.as_str() {
            "left" => current.translate(-step, 0.),
            "right" => current.translate(step, 0.),
            "up" => current.translate(0., -step),
            "down" => current.translate(0., step),
            "+" | "=" | "plus" => current.resize(layer, ratio),
            "-" | "minus" => current.resize(layer, 1. / ratio),
            "q" => current.rotate(-degrees, false),
            "e" => current.rotate(degrees, false),
            _ => return false,
        };
        self.push_design_snapshot(cx);
        self.write_placement(layer, next, true, cx);
        true
    }
}
