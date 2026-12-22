//! In-memory editor operations. No file or folder is changed until the
//! separate Save or reviewed Paint actions.
use super::*;
use crate::layer_assets::{AssetShape, Guide};

pub(super) enum RemovedLayer {
    Sticker {
        index: usize,
        artwork: Box<StickerLayer>,
        shape: Option<AssetShape>,
    },
    Cover {
        url: String,
        visible: bool,
        shape: Option<AssetShape>,
    },
    Label {
        text: String,
        fill: Option<String>,
        url: Option<String>,
        visible: bool,
        shape: Option<AssetShape>,
    },
}

impl Studio {
    pub(super) fn stickers(&self) -> &[StickerLayer] {
        self.design.sticker_layers.as_deref().unwrap_or_default()
    }
    pub(super) fn sticker(&self) -> Option<&StickerLayer> {
        self.stickers().get(self.active_sticker?)
    }
    pub(super) fn sticker_mut(&mut self) -> Option<&mut StickerLayer> {
        self.design
            .sticker_layers
            .as_mut()?
            .get_mut(self.active_sticker?)
    }
    pub(super) fn active_placement(&self, layer: Layer) -> Option<Placement> {
        if layer == Layer::Sticker {
            self.sticker().map(Placement::for_sticker)
        } else {
            Placement::read(layer, &self.design)
        }
    }
    pub(super) fn guidable_canvas(&self) -> bool {
        self.page == Page::Create
            && !self.showing_before
            && self.modal.is_none()
            && self.selection_page.is_none()
            && self.preview.is_some()
            && self.emoji_picker.is_none()
    }
    pub(super) fn active_guide(&self, cx: &Context<Self>) -> Option<(Layer, Guide)> {
        let (layer, placement) = self.arrange_layer(cx)?;
        let shape = match layer {
            Layer::Photo => self.layer_assets.cover,
            Layer::Label => self.layer_assets.label,
            Layer::Sticker => *self.layer_assets.stickers.get(self.active_sticker?)?,
            Layer::Color => None,
        }?;
        Some((
            layer,
            shape.guide(
                layer,
                placement,
                self.design.cover_fit_mode.as_deref() == Some("contain"),
            ),
        ))
    }
    pub(super) fn sticker_guides(&self) -> Vec<(usize, Guide)> {
        if !self.design.show_sticker || !self.guidable_canvas() {
            return vec![];
        }
        self.stickers()
            .iter()
            .zip(&self.layer_assets.stickers)
            .enumerate()
            .filter_map(|(index, (sticker, shape))| {
                let shape = (*shape).filter(|_| sticker.opacity > 0.)?;
                Some((
                    index,
                    shape.guide(Layer::Sticker, Placement::for_sticker(sticker), false),
                ))
            })
            .collect()
    }
    pub(super) fn select_sticker(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        if self.page != Page::Create
            || self.busy.is_some()
            || self.modal.is_some()
            || index >= self.stickers().len()
        {
            return false;
        }
        if self.active_sticker != Some(index) {
            self.placement_edit = None;
        }
        self.layer = Layer::Sticker;
        self.active_sticker = Some(index);
        self.emoji_picker = None;
        self.showing_before = false;
        cx.notify();
        true
    }
    pub(super) fn commit_sticker(
        &mut self,
        layer: StickerLayer,
        shape: AssetShape,
        replacing: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.push_design_snapshot(cx);
        let stack = self.design.sticker_layers.get_or_insert_with(Vec::new);
        let index = if let Some(index) = replacing {
            let (Some(previous), Some(previous_shape)) = (
                stack.get_mut(index),
                self.layer_assets.stickers.get_mut(index),
            ) else {
                return;
            };
            *previous = StickerLayer {
                scale: previous.scale,
                offset_x: previous.offset_x,
                offset_y: previous.offset_y,
                opacity: previous.opacity,
                rotation_deg: previous.rotation_deg,
                tint_hex: previous.tint_hex.clone(),
                ..layer
            };
            *previous_shape = Some(shape);
            index
        } else {
            if stack.len() >= MAX_STICKER_LAYERS {
                self.notice = Notice::Warn(format!(
                    "Remove a sticker before adding more than {MAX_STICKER_LAYERS}."
                ));
                cx.notify();
                return;
            }
            stack.push(layer);
            self.layer_assets.stickers.push(Some(shape));
            stack.len() - 1
        };
        self.design.show_sticker = true;
        self.placement_undo = None;
        self.select_sticker(index, cx);
        self.choose_design(cx);
    }
    pub(super) fn reorder_sticker(&mut self, forward: bool, cx: &mut Context<Self>) {
        let (Some(index), Some(stack)) = (self.active_sticker, self.design.sticker_layers.as_mut())
        else {
            return;
        };
        let next = if forward {
            index.checked_add(1)
        } else {
            index.checked_sub(1)
        };
        let Some(next) = next.filter(|value| *value < stack.len()) else {
            return;
        };
        self.push_design_snapshot(cx);
        let stack = self.design.sticker_layers.as_mut().expect("checked above");
        stack.swap(index, next);
        self.layer_assets.stickers.swap(index, next);
        self.active_sticker = Some(next);
        self.placement_undo = None;
        self.placement_edit = None;
        self.choose_design(cx);
    }
    pub(super) fn remove_editor_layer(&mut self, layer: Layer, cx: &mut Context<Self>) {
        if self.page != Page::Create {
            return;
        }
        let snapshot = self.capture_design_snapshot(cx);
        let removed = match layer {
            Layer::Sticker => {
                let (Some(index), Some(stack)) =
                    (self.active_sticker, self.design.sticker_layers.as_mut())
                else {
                    return;
                };
                if index >= stack.len() {
                    return;
                }
                let artwork = Box::new(stack.remove(index));
                let shape = self.layer_assets.stickers.remove(index);
                self.active_sticker = if stack.is_empty() {
                    None
                } else {
                    Some(index.min(stack.len() - 1))
                };
                self.emoji_picker = None;
                RemovedLayer::Sticker {
                    index,
                    artwork,
                    shape,
                }
            }
            Layer::Photo => {
                let Some(url) = self.design.custom_cover_data_url.take() else {
                    return;
                };
                self.design.custom_cover_path = None;
                let shape = self.layer_assets.cover.take();
                RemovedLayer::Cover {
                    url,
                    visible: self.design.show_cover,
                    shape,
                }
            }
            Layer::Label => {
                let url = self.design.text_overlay_data_url.take();
                let text = self.badge.read(cx).value().to_owned();
                if text.is_empty() && url.is_none() {
                    return;
                }
                self.badge.update(cx, |i, cx| i.set_value("", cx));
                let shape = self.layer_assets.label.take();
                RemovedLayer::Label {
                    text,
                    fill: self.design.text_color_hex.clone(),
                    url,
                    visible: self.design.show_text,
                    shape,
                }
            }
            Layer::Color => return,
        };
        self.design_history.push(snapshot);
        self.removed_layer = Some(removed);
        self.placement_undo = None;
        self.placement_edit = None;
        self.choose_design(cx);
    }
    pub(super) fn can_undo_remove(&self, cx: &Context<Self>) -> bool {
        match self.removed_layer.as_ref() {
            Some(RemovedLayer::Sticker { .. }) => self.stickers().len() < MAX_STICKER_LAYERS,
            Some(RemovedLayer::Cover { .. }) => self.design.custom_cover_data_url.is_none(),
            Some(RemovedLayer::Label { .. }) => {
                self.design.text_overlay_data_url.is_none()
                    && self.badge.read(cx).value().is_empty()
            }
            None => false,
        }
    }
    pub(super) fn undo_remove(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Create || !self.can_undo_remove(cx) {
            return;
        }
        let Some(removed) = self.removed_layer.take() else {
            return;
        };
        match removed {
            RemovedLayer::Sticker {
                index,
                artwork,
                shape,
            } => {
                let stack = self.design.sticker_layers.get_or_insert_with(Vec::new);
                let index = index.min(stack.len());
                stack.insert(index, *artwork);
                self.layer_assets.stickers.insert(index, shape);
                self.active_sticker = Some(index);
                self.layer = Layer::Sticker;
            }
            RemovedLayer::Cover {
                url,
                visible,
                shape,
            } => {
                self.design.custom_cover_data_url = Some(url);
                self.design.show_cover = visible;
                self.layer_assets.cover = shape;
                self.layer = Layer::Photo;
            }
            RemovedLayer::Label {
                text,
                fill,
                url,
                visible,
                shape,
            } => {
                self.design.text_overlay_data_url = url;
                self.design.show_text = visible;
                self.design.text_color_hex = fill;
                self.sync_badge_color(cx);
                self.layer_assets.label = shape;
                self.badge
                    .update(cx, |input, cx| input.set_value(&text, cx));
                self.layer = Layer::Label;
            }
        }
        self.choose_design(cx);
    }

    pub(super) fn channel_value(&self, ch: Channel) -> f32 {
        if ch.is_gradient()
            && let Some(g) = &self.design.gradient
        {
            return ch.read_gradient(g, self.gradient_stop);
        }
        self.sticker()
            .and_then(|s| ch.read_sticker(s))
            .unwrap_or_else(|| ch.read_exact(&self.design))
    }
}
