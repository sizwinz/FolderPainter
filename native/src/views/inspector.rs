use super::*;

impl Studio {
    fn slider(&self, cx: &Context<Self>, ch: Channel) -> Div {
        let t = self.theme;
        let value = self.channel_value(ch);
        let (min, max) = ch.limits();
        let original = hsla(
            self.design.hue / 360.,
            self.design.saturation,
            self.design.lightness,
            1.,
        );
        let geometry = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let box_for_draw = geometry.clone();
        let bar = canvas(
            move |b, _, _| box_for_draw.set(b),
            move |b, _, w, _| {
                let width = (f32::from(b.size.width) - 16.).max(1.);
                let origin = b.origin.x + px(8.);
                let y = b.origin.y + b.size.height * 0.5;
                let progress = ((value - min as f32) / (max - min) as f32).clamp(0., 1.);
                let x = origin + px(width * progress);
                let steps = if matches!(ch, Channel::Hue | Channel::Saturation | Channel::Lightness)
                {
                    64
                } else {
                    1
                };
                for i in 0..steps {
                    let f = i as f32 / steps as f32;
                    let col = match ch {
                        Channel::Hue => hsla(f, 0.76, 0.55, 1.),
                        Channel::Saturation => hsla(original.h, f, original.l, 1.),
                        Channel::Lightness => hsla(original.h, original.s, f, 1.),
                        _ => rgb(t.edge).into(),
                    };
                    w.paint_quad(fill(
                        Bounds::new(
                            point(origin + px(f * width), y - px(3.)),
                            size(px(width / steps as f32 + 0.5), px(6.)),
                        ),
                        col,
                    ));
                }
                if steps == 1 {
                    w.paint_quad(fill(
                        Bounds::new(
                            point(origin, y - px(3.)),
                            size(px(width * progress), px(6.)),
                        ),
                        rgb(t.primary),
                    ));
                }
                w.paint_quad(
                    fill(
                        Bounds::new(point(x - px(8.), y - px(8.)), size(px(16.), px(16.))),
                        rgb(t.panel),
                    )
                    .corner_radii(px(8.))
                    .border_widths(px(2.))
                    .border_color(rgb(t.ink)),
                );
            },
        )
        .size_full();
        let track = div()
            .id(format!("slider-{ch:?}"))
            .role(Role::Slider)
            .focusable()
            .tab_index(0)
            .aria_label(self.tr(ch.label()))
            .aria_numeric_value(value as f64)
            .aria_min_numeric_value(min as f64)
            .aria_max_numeric_value(max as f64)
            .aria_numeric_value_step(1.)
            .flex_1()
            .min_w_0()
            .h(px(32.))
            .cursor_pointer()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(t.panel))
            .focus_visible(move |s| s.border_color(rgb(t.focus)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let drag = SliderDrag {
                        channel: ch,
                        bounds: geometry.get(),
                    };
                    this.slider = Some(drag);
                    this.set_channel(ch, drag.value(e.position.x), cx);
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let step = if e.keystroke.modifiers.shift { 10. } else { 1. };
                let value = this.channel_value(ch);
                let v = match e.keystroke.key.as_str() {
                    "left" | "down" => value - step,
                    "right" | "up" => value + step,
                    "home" => min as f32,
                    "end" => max as f32,
                    _ => return,
                };
                this.set_exact_channel(ch, v.clamp(min as f32, max as f32), cx);
                cx.stop_propagation();
            }))
            .child(bar);
        column()
            .flex_none()
            .gap(px(0.))
            .child(
                row()
                    .justify_between()
                    .child(label(self.tr(ch.label())))
                    .when(ch.is_placement(), |row| {
                        row.child(
                            self.button(
                                cx,
                                format!("edit-{ch:?}"),
                                format!("{}{}", (value * 100.).round() / 100., ch.unit()),
                                Cmd::EditPlacement(ch),
                                Style::Ghost,
                                true,
                            )
                            .h(px(29.))
                            .aria_label(i18n::format_translation(
                                self.language(),
                                "Enter exact {control} ({unit})",
                                &[("control", self.tr(ch.label())), ("unit", ch.unit())],
                            )),
                        )
                    })
                    .when(!ch.is_placement(), |row| {
                        row.child(self.hint(format!("{}{}", value.round(), ch.unit())))
                    }),
            )
            .when(self.placement_edit == Some(ch), |el| {
                el.child(
                    column()
                        .gap(px(5.))
                        .child(
                            row()
                                .flex_wrap()
                                .child(div().w(px(112.)).child(self.placement_field.clone()))
                                .child(self.button(
                                    cx,
                                    "commit",
                                    "Use value",
                                    Cmd::CommitPlacementValue,
                                    Style::Normal,
                                    true,
                                ))
                                .child(self.button(
                                    cx,
                                    "cancel-entry",
                                    "Cancel",
                                    Cmd::ClosePlacementValue,
                                    Style::Ghost,
                                    true,
                                )),
                        )
                        .child(self.hint(format!("{min}–{max} {}", ch.unit()))),
                )
            })
            .child(row().child(track))
    }

    fn swatches(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut body = row().flex_wrap().gap(px(6.));
        for (i, p) in self.presets.iter().enumerate() {
            let on = self.design.hue == p.hue
                && self.design.saturation == p.saturation
                && self.design.lightness == p.lightness;
            let mut cell = self
                .action(cx, ("preset", i), p.name.clone(), Cmd::SelectColor(i), true)
                .aria_selected(on)
                .size(px(43.))
                .flex_none()
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .relative()
                .when(on, |e| e.bg(rgb(t.soft)).border_color(rgb(t.ink)));
            if let Some(pic) = self.swatches.get(i) {
                cell = cell.child(img(pic.clone()).size(px(33.)));
            } else {
                cell = cell.child(div().size(px(22.)).rounded_full().bg(hsla(
                    p.hue / 360.,
                    p.saturation,
                    p.lightness,
                    1.,
                )));
            }
            if on {
                cell = cell.child(
                    div()
                        .absolute()
                        .right(px(1.))
                        .bottom(px(1.))
                        .rounded_full()
                        .bg(rgb(t.ink))
                        .size(px(14.))
                        .child(glyph(Glyph::Check, t.panel, 14.)),
                );
            }
            body = body.child(cell);
        }
        body
    }

    fn color_fields(&self, cx: &Context<Self>) -> Div {
        let label_text = self
            .presets
            .iter()
            .find(|p| {
                self.design.hue == p.hue
                    && self.design.saturation == p.saturation
                    && self.design.lightness == p.lightness
            })
            .map_or("Custom", |p| p.name.as_str());
        column()
            .gap(px(16.))
            .flex_none()
            .child(
                row()
                    .justify_between()
                    .child(label(self.tr("Presets")))
                    .child(self.hint(label_text)),
            )
            .child(self.swatches(cx))
            .child(self.divider())
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(label("Custom color"))
                    .child(
                        row()
                            .gap(px(6.))
                            .child(div().w(px(106.)).child(self.hex.clone()))
                            .child(self.button(
                                cx,
                                "hex",
                                "Use hex",
                                Cmd::CommitHex,
                                Style::Normal,
                                true,
                            )),
                    ),
            )
            .children(
                [Channel::Hue, Channel::Saturation, Channel::Lightness]
                    .into_iter()
                    .map(|ch| self.slider(cx, ch)),
            )
    }

    fn tools(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        self.segmented().flex_none().children(
            [
                (Layer::Label, "Label", Glyph::Label),
                (Layer::Photo, "Photo", Glyph::Photo),
                (Layer::Sticker, "Sticker", Glyph::Sticker),
                (Layer::Color, "Color", Glyph::Paint),
            ]
            .map(|(layer, name, icon)| {
                let on = layer == self.layer;
                let fg = if on { t.ink } else { t.dim };
                self.action(cx, name, name, Cmd::Layer(layer), true)
                    .flex_1()
                    .h(px(48.))
                    .role(Role::Tab)
                    .aria_selected(on)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .when(on, |el| {
                        el.bg(rgb(if t.dark { 0x343a39 } else { 0xffffff }))
                    })
                    .child(glyph(icon, fg, 18.))
                    .child(
                        self.hint(name)
                            .text_color(rgb(fg))
                            .text_size(px(12.))
                            .line_height(px(15.)),
                    )
            }),
        )
    }

    fn label_fields(&self, cx: &Context<Self>) -> Div {
        let artwork = self.label_is_artwork(cx);
        let has_text =
            self.design.text_overlay_data_url.is_some() || !self.badge.read(cx).value().is_empty();
        column()
            .flex_none()
            .gap(px(10.))
            .child(
                row()
                    .justify_between()
                    .child(label(if artwork { "Preserved label artwork" } else { "Text or emoji" }))
                    .when(has_text, |e| {
                        e.child(self.button(
                            cx,
                            "remove-label",
                            "Remove",
                            Cmd::RemoveLabel,
                            Style::Ghost,
                            true,
                        ))
                    }),
            )
            .when(artwork, |el| el.child(self.hint(
                "Move, resize or rotate these exact pixels. Remove the artwork before adding new text."
            ).whitespace_normal()))
            .when(!artwork, |el| {
                el.child(self.badge.clone())
                    .child(self.hint("Up to 16 characters. Short labels stay readable in Explorer."))
                    .child(self.text_color_fields(cx))
            })
            .when(has_text, |e| {
                e.children(
                    [
                        Channel::TextSize,
                        Channel::TextX,
                        Channel::TextY,
                        Channel::TextRotation,
                    ]
                    .into_iter()
                    .map(|ch| self.slider(cx, ch)),
                )
            })
    }

    fn image_fields(&self, cx: &Context<Self>, cover: bool) -> Div {
        let has = if cover {
            self.design.custom_cover_data_url.is_some()
        } else {
            self.sticker().is_some()
        };
        let layer = if cover { "photo" } else { "sticker" };
        let pick = if cover { Pick::Cover } else { Pick::Sticker };
        let remove = if cover {
            Cmd::RemoveCover
        } else {
            Cmd::RemoveSticker
        };
        let action = if !cover {
            "Add"
        } else if has {
            "Replace"
        } else {
            "Choose"
        };
        let can_add = cover || self.stickers().len() < MAX_STICKER_LAYERS;
        let mut body = column()
            .gap(px(13.))
            .flex_none()
            .child(label(if cover { "Photo cover" } else { "Stickers" }))
            .child(self.hint(if cover {
                "Your photo fills the front of the folder."
            } else {
                "Add emoji and images. Select a sticker on the canvas or in Layers."
            }))
            .child(
                row()
                    .child(
                        self.button(
                            cx,
                            "choose-image",
                            format!("{action} {layer}…"),
                            Cmd::Pick(pick),
                            Style::Normal,
                            can_add,
                        )
                        .flex_1(),
                    )
                    .when(!cover, |e| {
                        e.child(
                            self.button(
                                cx,
                                "emoji",
                                if self.emoji_picker.is_some() {
                                    "Close emoji"
                                } else {
                                    "Add emoji…"
                                },
                                Cmd::ToggleEmojiPicker,
                                Style::Normal,
                                can_add || self.emoji_picker.is_some(),
                            )
                            .track_focus(&self.emoji_focus)
                            .aria_selected(self.emoji_picker.is_some()),
                        )
                    })
                    .when(has, |e| {
                        e.child(self.button(
                            cx,
                            "remove-image",
                            "Remove",
                            remove,
                            Style::Ghost,
                            true,
                        ))
                    }),
            );
        if !cover {
            if let Some(sticker) = self.sticker() {
                body = body.child(label(format!("Selected · {}", sticker.name)).truncate());
            }
            if !can_add {
                body = body.child(self.hint(format!(
                    "{} / {MAX_STICKER_LAYERS} stickers. Remove one to add more.",
                    self.stickers().len()
                )));
            }
            if let Some(picker) = &self.emoji_picker {
                body = body.child(picker.clone());
            }
        }
        if has && cover {
            let contain = self.design.cover_fit_mode.as_deref() == Some("contain");
            body = body
                .child(self.button(
                    cx,
                    "fit",
                    if contain {
                        "Fit: contain · switch to fill"
                    } else {
                        "Fit: fill · switch to contain"
                    },
                    Cmd::ToggleFit,
                    Style::Normal,
                    true,
                ))
                .children(
                    [
                        Channel::CoverSize,
                        Channel::CoverX,
                        Channel::CoverY,
                        Channel::CoverRotation,
                    ]
                    .into_iter()
                    .map(|ch| self.slider(cx, ch)),
                );
        } else if has {
            let index = self.active_sticker.unwrap_or_default();
            body = body
                .child(
                    row()
                        .flex_wrap()
                        .child(self.button(
                            cx,
                            "raise-sticker",
                            "Bring forward",
                            Cmd::ReorderSticker(true),
                            Style::Ghost,
                            index + 1 < self.stickers().len(),
                        ))
                        .child(self.button(
                            cx,
                            "lower-sticker",
                            "Send backward",
                            Cmd::ReorderSticker(false),
                            Style::Ghost,
                            index > 0,
                        ))
                        .child(self.button(
                            cx,
                            "replace-sticker",
                            "Replace image…",
                            Cmd::Pick(Pick::ReplaceSticker(index)),
                            Style::Ghost,
                            true,
                        )),
                )
                .child(
                    self.button(
                        cx,
                        "tint",
                        if self
                            .sticker()
                            .is_some_and(|sticker| sticker.tint_hex.is_some())
                        {
                            "Remove tint"
                        } else {
                            "Tint white"
                        },
                        Cmd::ToggleTint,
                        Style::Normal,
                        true,
                    ),
                )
                .children(
                    [
                        Channel::StickerSize,
                        Channel::StickerX,
                        Channel::StickerY,
                        Channel::StickerRotation,
                        Channel::Opacity,
                    ]
                    .into_iter()
                    .map(|ch| self.slider(cx, ch)),
                );
        }
        body
    }

    fn sticker_stack(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut list = column().gap(px(4.));
        for (index, sticker) in self.stickers().iter().enumerate().rev() {
            let selected = self.layer == Layer::Sticker && self.active_sticker == Some(index);
            list = list.child(
                self.action(
                    cx,
                    format!("layer-sticker-{index}"),
                    format!("Select {}", sticker.name),
                    Cmd::SelectSticker(index),
                    true,
                )
                .h(px(36.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .aria_selected(selected)
                .when(selected, |e| e.bg(rgb(t.tint)).border_color(rgb(t.accent)))
                .child(glyph(Glyph::Sticker, t.dim, 17.))
                .child(label(&sticker.name).flex_1().truncate())
                .child(self.hint(if index + 1 == self.stickers().len() {
                    "Top sticker"
                } else {
                    "Sticker"
                })),
            );
        }
        column()
            .gap(px(6.))
            .child(
                row()
                    .justify_between()
                    .child(label("Sticker layers"))
                    .child(self.hint(format!("{} / {MAX_STICKER_LAYERS}", self.stickers().len()))),
            )
            .child(
                div()
                    .id("sticker-layer-stack")
                    .max_h(px(120.))
                    .overflow_y_scroll()
                    .child(list),
            )
    }

    fn layers(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let text = self.badge.read(cx).value();
        let label_value = if !text.is_empty() {
            text.to_owned()
        } else if self.design.text_overlay_data_url.is_some() {
            "Image label".into()
        } else {
            "Add text or emoji".into()
        };
        let mut list = column().gap(px(3.)).flex_none().child(
            row()
                .justify_between()
                .child(label(self.tr("Layers")))
                .when(self.can_undo_remove(cx), |row| {
                    row.child(self.button(
                        cx,
                        "undo-layer-removal",
                        "Undo removal",
                        Cmd::UndoRemove,
                        Style::Ghost,
                        true,
                    ))
                }),
        );
        if self.stickers().is_empty() {
            list = list.child(
                self.action(
                    cx,
                    "no-sticker-layers",
                    "Add sticker",
                    Cmd::Layer(Layer::Sticker),
                    true,
                )
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .child(glyph(Glyph::Sticker, t.dim, 17.))
                .child(self.hint("Add a sticker")),
            );
        }
        if !self.stickers().is_empty() && self.layer != Layer::Sticker {
            list = list.child(
                self.action(
                    cx,
                    "open-sticker-layers",
                    "Manage stickers",
                    Cmd::Layer(Layer::Sticker),
                    true,
                )
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .child(glyph(Glyph::Sticker, t.dim, 17.))
                .child(label(format!("{} sticker layers", self.stickers().len()))),
            );
        }
        for (layer, icon, title, value) in [
            (Layer::Label, Glyph::Label, "Label", label_value),
            (
                Layer::Photo,
                Glyph::Photo,
                "Cover",
                if self.design.custom_cover_data_url.is_some() {
                    "Added"
                } else {
                    "Add photo"
                }
                .into(),
            ),
            (
                Layer::Color,
                Glyph::Paint,
                "Base",
                self.committed_color().hex,
            ),
        ] {
            list = list.child(
                self.action(
                    cx,
                    format!("select-{layer:?}"),
                    format!("Edit {title}"),
                    Cmd::Layer(layer),
                    true,
                )
                .h(px(38.))
                .flex()
                .items_center()
                .gap(px(9.))
                .px(px(8.))
                .aria_selected(self.layer == layer)
                .when(self.layer == layer, |el| el.bg(rgb(t.surface)))
                .child(glyph(icon, t.dim, 17.))
                .child(label(title))
                .child(self.hint(value).flex_1().truncate().text_right())
                .child(glyph(Glyph::Chevron, t.dim, 14.)),
            );
        }
        list
    }

    fn selected_layer_visibility(&self, cx: &Context<Self>) -> Div {
        let (name, visible, exists) = match self.layer {
            Layer::Color => ("folder base", self.design.show_base, true),
            Layer::Label => (
                "label",
                self.design.show_text,
                !self.badge.read(cx).value().is_empty()
                    || self.design.text_overlay_data_url.is_some(),
            ),
            Layer::Photo => (
                "photo cover",
                self.design.show_cover,
                self.design.custom_cover_data_url.is_some(),
            ),
            Layer::Sticker => (
                "sticker group",
                self.design.show_sticker,
                !self.stickers().is_empty(),
            ),
        };
        if !exists {
            return div();
        }
        row().justify_end().child(self.button(
            cx,
            "layer-visibility",
            format!("{} {name}", if visible { "Hide" } else { "Show" }),
            Cmd::ToggleLayerVisibility(self.layer),
            Style::Ghost,
            true,
        ))
    }

    pub(super) fn inspector(&self, cx: &Context<Self>, compact: bool) -> Div {
        let create = self.page == Page::Create;
        let can_reset = self.design.custom_cover_data_url.is_some()
            || !self.stickers().is_empty()
            || self.design.text_overlay_data_url.is_some()
            || !self.badge.read(cx).value().is_empty()
            || self.edit_origin.is_some();
        let mut fields = column().gap(px(19.)).px(px(21.)).py(px(18.)).flex_none();
        if create {
            fields = fields
                .child(self.tools(cx))
                .child(self.selected_layer_visibility(cx))
                .when(
                    self.layer == Layer::Sticker && !self.stickers().is_empty(),
                    |e| e.child(self.sticker_stack(cx)),
                )
                .child(match self.layer {
                    Layer::Color => self.color_fields(cx),
                    Layer::Label => self.label_fields(cx),
                    Layer::Photo => self.image_fields(cx, true),
                    Layer::Sticker => self.image_fields(cx, false),
                })
                .when(self.arrange_layer(cx).is_some(), |body| {
                    body.child(
                        row()
                            .flex_wrap()
                            .justify_between()
                            .child(self.hint("Select a value to enter exact numbers."))
                            .child(self.button(
                                cx,
                                "reset-placement",
                                "Reset placement",
                                Cmd::ResetPlacement,
                                Style::Ghost,
                                true,
                            )),
                    )
                })
                .child(self.divider())
                .child(self.layers(cx));
        } else {
            fields = fields.child(self.color_fields(cx));
        }
        let title = row()
            .px(px(21.))
            .h(px(60.))
            .flex_none()
            .justify_between()
            .child(heading(if create {
                self.tr("Make an Icon")
            } else {
                self.tr("Folder color")
            }))
            .when(create && can_reset, |e| {
                e.child(self.button(
                    cx,
                    "reset",
                    "Start over",
                    Cmd::NewDesign,
                    Style::Ghost,
                    true,
                ))
            });
        self.group()
            .when(!compact, |el| el.h_full())
            .overflow_hidden()
            .child(title)
            .child(self.divider())
            .child(
                column()
                    .id(format!("fields-{create}-{:?}", self.layer))
                    .min_h_0()
                    .when(!compact, |e| e.flex_1().overflow_y_scroll())
                    .when(compact, |e| e.flex_none())
                    .child(fields),
            )
            .child(self.divider())
            .child({
                let origin = self.edit_origin.as_ref().filter(|_| create);
                let ready = self.preview_ready() && self.bridge.is_some() && !self.showing_before;
                column()
                    .px(px(21.))
                    .py(px(14.))
                    .flex_none()
                    .gap(px(6.))
                    .when_some(origin, |el, design| {
                        el.child(self.hint(format!(
                            "Editing {} · Already-painted folders stay unchanged.",
                            design.name
                        )))
                    })
                    .child({
                        let disabled_tip = if self.bridge.is_none() {
                            Some("Open a library to save icons.")
                        } else if !ready {
                            Some("Finish loading the preview or exit placement editing to save.")
                        } else {
                            None
                        };
                        row()
                            .flex_wrap()
                            .when(origin.is_some(), |el| {
                                el.child(
                                    self.button(
                                        cx,
                                        "update-saved",
                                        "Update saved design",
                                        Cmd::UpdateSavedDesign,
                                        Style::Normal,
                                        ready,
                                    )
                                    .when_some(disabled_tip, |b, tip| {
                                        b.tooltip(super::symbols_grid::caption(
                                            tip.into(),
                                            self.theme,
                                        ))
                                    })
                                    .flex_1()
                                    .h(px(37.)),
                                )
                            })
                            .child(
                                self.button(
                                    cx,
                                    "save",
                                    if origin.is_some() {
                                        "Save a copy"
                                    } else {
                                        self.tr("Save to My Icons")
                                    },
                                    Cmd::Save,
                                    if origin.is_some() {
                                        Style::Ghost
                                    } else {
                                        Style::Normal
                                    },
                                    ready,
                                )
                                .when_some(disabled_tip, |b, tip| {
                                    b.tooltip(super::symbols_grid::caption(tip.into(), self.theme))
                                })
                                .flex_1()
                                .h(px(37.)),
                            )
                    })
            })
    }
}
