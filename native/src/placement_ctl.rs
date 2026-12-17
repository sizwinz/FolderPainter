//! Controller state for one reversible, in-memory placement gesture.
use super::*;
use crate::placement::{Gesture, Handle, ICON_SIZE, Placement};
use gpui::{KeyDownEvent, Point};

#[derive(Clone, Copy)]
pub(super) struct CanvasDrag {
    gesture: Gesture,
    bounds: Bounds<Pixels>,
}

pub(super) struct CanvasPress {
    pub layer: Layer,
    pub handle: Handle,
    pub bounds: Bounds<Pixels>,
    pub position: Point<Pixels>,
}

fn to_canvas(bounds: Bounds<Pixels>, position: Point<Pixels>) -> [f32; 2] {
    let relative = position - bounds.origin;
    [
        f32::from(relative.x) * ICON_SIZE / f32::from(bounds.size.width).max(1.),
        f32::from(relative.y) * ICON_SIZE / f32::from(bounds.size.height).max(1.),
    ]
}

impl Studio {
    pub(super) fn arrange_layer(&self, cx: &Context<Self>) -> Option<(Layer, Placement)> {
        if self.page != Page::Create
            || self.showing_before
            || self.modal.is_some()
            || self.selection_page.is_some()
            || self.preview.is_none()
            || self.emoji_picker.is_some()
        {
            return None;
        }
        // Use the exact visible layer, never apply an edit to the last tool
        // merely because its asset remained in memory.
        let visible = match self.layer {
            Layer::Photo => self.design.show_cover && self.design.custom_cover_data_url.is_some(),
            Layer::Sticker => self.design.show_sticker && self.design.sticker_data_url.is_some(),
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
        Placement::read(self.layer, &self.design).map(|p| (self.layer, p))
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
        self.canvas_drag = Some(CanvasDrag {
            gesture: Gesture::new(layer, handle, placement, to_canvas(bounds, position)),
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
        if self.busy.is_none() && self.layer == drag.gesture.layer {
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
            if cancel {
                self.write_placement(g.layer, g.start, false, cx);
            } else if Placement::read(g.layer, &self.design) != Some(g.start) {
                self.placement_undo = Some((g.layer, g.start));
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
        let Some(previous) = Placement::read(layer, &self.design) else {
            return;
        };
        if previous == changed {
            return;
        }
        if remember {
            self.placement_undo = Some((layer, previous));
        }
        changed.write(layer, &mut self.design);
        self.request_preview(Source::Draft, Mode::Adjust, cx);
    }

    pub(super) fn placement_undo(&mut self, cx: &mut Context<Self>) {
        if let Some((layer, previous)) = self.placement_undo.filter(|(l, _)| *l == self.layer) {
            self.placement_undo = None;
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
        self.write_placement(layer, next, true, cx);
        true
    }
}
