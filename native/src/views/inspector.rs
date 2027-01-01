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
                    let snapshot = this.capture_design_snapshot(cx);
                    this.design_history.begin_gesture(snapshot);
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
                this.push_design_snapshot(cx);
                this.set_exact_channel(ch, v.clamp(min as f32, max as f32), cx);
                cx.stop_propagation();
            }))
            .child(bar);
        column()
            .w_full()
            .min_w_0()
            .flex_none()
            .gap(px(0.))
            .child(
                row()
                    .w_full()
                    .min_w_0()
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
            .child(row().w_full().min_w_0().child(track))
    }

    fn swatches(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut body = row().w_full().min_w_0().flex_wrap().gap(px(6.));
        for (i, p) in self.presets.iter().enumerate() {
            let on = !self.using_windows_accent
                && self.design.hue == p.hue
                && self.design.saturation == p.saturation
                && self.design.lightness == p.lightness;
            let mut cell = self
                .action(cx, ("preset", i), p.name.clone(), Cmd::SelectColor(i), true)
                .aria_selected(on)
                .size(px(40.))
                .flex_none()
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .relative()
                .when(on, |e| e.bg(rgb(t.soft)).border_color(rgb(t.ink)));
            if let Some(pic) = self.swatches.get(i) {
                cell = cell.child(img(pic.clone()).size(px(30.)));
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

    fn windows_accent_row(&self, cx: &Context<Self>) -> Option<Div> {
        let accent = self.windows_accent.as_ref()?;
        let t = self.theme;
        let on = self.using_windows_accent && self.design.gradient.is_none();
        let preview = if let Some(pic) = &self.windows_accent_swatch {
            img(pic.clone())
                .size(px(28.))
                .flex_none()
                .into_any_element()
        } else {
            div()
                .size(px(20.))
                .flex_none()
                .rounded_full()
                .bg(hsla(
                    accent.hue / 360.,
                    accent.saturation,
                    accent.lightness,
                    1.,
                ))
                .into_any_element()
        };
        Some(
            div().w_full().min_w_0().child(
                self.action(
                    cx,
                    "windows-accent-preset",
                    format!("Windows Accent {}", accent.hex),
                    Cmd::SelectWindowsAccent,
                    true,
                )
                .aria_selected(on)
                .tooltip(super::symbols_grid::caption(
                    "Follows your Windows accent color while FolderPainter is open. Painted folders keep their icon until you re-apply."
                        .into(),
                    t,
                ))
                .w_full()
                .h(px(42.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(9.))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(if on { t.ink } else { t.edge }))
                .bg(rgb(if on { t.soft } else { t.surface }))
                .child(preview)
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(px(0.))
                        .child(
                            label(self.tr("Windows Accent"))
                                .text_size(px(12.5))
                                .truncate(),
                        )
                        .child(self.hint(&accent.hex).text_size(px(11.))),
                )
                .when(on, |el| {
                    el.child(
                        div()
                            .size(px(16.))
                            .flex_none()
                            .rounded_full()
                            .bg(rgb(t.ink))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph(Glyph::Check, t.panel, 12.)),
                    )
                }),
            ),
        )
    }

    fn color_fields(&self, cx: &Context<Self>) -> Div {
        let label_text = if self.using_windows_accent && self.design.gradient.is_none() {
            "Windows Accent"
        } else {
            self.presets
                .iter()
                .find(|p| {
                    self.design.hue == p.hue
                        && self.design.saturation == p.saturation
                        && self.design.lightness == p.lightness
                })
                .map_or("Custom", |p| p.name.as_str())
        };
        column()
            .w_full()
            .min_w_0()
            .gap(px(16.))
            .flex_none()
            .child(
                row()
                    .w_full()
                    .min_w_0()
                    .justify_between()
                    .child(label(self.tr("Presets")))
                    .child(self.hint(label_text)),
            )
            .child(self.swatches(cx))
            .when_some(self.windows_accent_row(cx), |col, row| col.child(row))
            .child(self.divider())
            .child(
                column()
                    .w_full()
                    .min_w_0()
                    .gap(px(4.))
                    .flex_none()
                    .child(
                        row()
                            .w_full()
                            .min_w_0()
                            .justify_between()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(label("Custom color"))
                            .child(
                                row()
                                    .min_w_0()
                                    .gap(px(6.))
                                    .child(div().w(px(96.)).min_w_0().child(self.hex.clone()))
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
                    .when_some(self.hex_error.as_deref(), |el, err| {
                        el.child(
                            self.hint(err)
                                .whitespace_normal()
                                .text_size(px(12.))
                                .text_color(rgb(self.theme.warning)),
                        )
                    }),
            )
            .children(
                [Channel::Hue, Channel::Saturation, Channel::Lightness]
                    .into_iter()
                    .map(|ch| self.slider(cx, ch)),
            )
            .child(self.divider())
            .child(self.gradient_fields(cx))
    }

    fn gradient_fields(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let enabled = self.design.gradient.is_some();
        let mut section = column().w_full().min_w_0().flex_none().gap(px(12.)).child(
            row()
                .w_full()
                .min_w_0()
                .justify_between()
                .child(label(self.tr("Gradient")).font_weight(FontWeight::SEMIBOLD))
                .child(
                    self.button(
                        cx,
                        "gradient-toggle",
                        if enabled { "On" } else { "Off" },
                        Cmd::ToggleGradient,
                        if enabled {
                            Style::Active
                        } else {
                            Style::Normal
                        },
                        true,
                    )
                    .h(px(28.))
                    .aria_selected(enabled),
                ),
        );
        let Some(g) = &self.design.gradient else {
            return section.child(
                self.hint("Turn on to blend 2 or 3 colors (Linear, Radial, or Conic) with per-stop opacity.")
                    .text_size(px(12.))
                    .whitespace_normal(),
            );
        };
        let active_idx = self.gradient_stop.min(g.stops.len().saturating_sub(1));
        let kinds = self.segmented().w_full().min_w_0().children(
            [
                (GradientKind::Linear, "Linear"),
                (GradientKind::Radial, "Radial"),
                (GradientKind::Conic, "Conic"),
            ]
            .map(|(kind, name)| {
                let on = g.kind == kind;
                self.button(
                    cx,
                    format!("grad-kind-{name}"),
                    name,
                    Cmd::SetGradientKind(kind),
                    if on { Style::Active } else { Style::Ghost },
                    true,
                )
                .flex_1()
                .min_w_0()
                .px(px(4.))
                .h(px(28.))
                .aria_selected(on)
            }),
        );
        let mut stops_row = row()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(8.))
            .items_center();
        for (i, stop) in g.stops.iter().enumerate() {
            let on = i == active_idx;
            let color = from_hex(&stop.color_hex)
                .map(|c| hsla(c.h, c.s, c.l, stop.opacity))
                .unwrap_or_else(|_| hsla(0.5, 0.5, 0.5, stop.opacity));
            stops_row = stops_row.child(
                self.action(
                    cx,
                    ("grad-stop", i),
                    format!("Stop {}: {}", i + 1, stop.color_hex),
                    Cmd::SelectGradientStop(i),
                    true,
                )
                .size(px(34.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .border_2()
                .border_color(rgb(if on { t.accent } else { t.edge }))
                .aria_selected(on)
                .child(div().size(px(24.)).rounded_full().bg(color)),
            );
        }
        if g.stops.len() < 3 {
            stops_row = stops_row.child(
                self.button(
                    cx,
                    "grad-add-stop",
                    "+ Add stop",
                    Cmd::AddGradientStop,
                    Style::Normal,
                    true,
                )
                .h(px(28.)),
            );
        }
        if g.stops.len() > 2 {
            stops_row = stops_row.child(
                self.button(
                    cx,
                    "grad-remove-stop",
                    "Remove",
                    Cmd::RemoveGradientStop,
                    Style::Ghost,
                    true,
                )
                .h(px(28.)),
            );
        }
        section = section
            .child(kinds)
            .child(stops_row)
            .child(
                column()
                    .w_full()
                    .min_w_0()
                    .gap(px(4.))
                    .flex_none()
                    .child(
                        row()
                            .w_full()
                            .min_w_0()
                            .justify_between()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(label(format!("Stop {} color", active_idx + 1)))
                            .child(
                                row()
                                    .min_w_0()
                                    .gap(px(6.))
                                    .child(
                                        div().w(px(96.)).min_w_0().child(self.gradient_hex.clone()),
                                    )
                                    .child(self.button(
                                        cx,
                                        "grad-hex",
                                        "Use hex",
                                        Cmd::CommitGradientHex,
                                        Style::Normal,
                                        true,
                                    )),
                            ),
                    )
                    .when_some(self.gradient_hex_error.as_deref(), |el, err| {
                        el.child(
                            self.hint(err)
                                .whitespace_normal()
                                .text_size(px(12.))
                                .text_color(rgb(self.theme.warning)),
                        )
                    }),
            )
            .when(g.kind != GradientKind::Radial, |el| {
                el.child(self.slider(cx, Channel::GradientAngle))
            })
            .child(self.slider(cx, Channel::GradientOpacity))
            .child(self.slider(cx, Channel::GradientPosition));
        section
    }

    fn tools(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        self.segmented().w_full().min_w_0().flex_none().children(
            [
                (Layer::Color, "Color", Glyph::Paint),
                (Layer::Label, "Label", Glyph::Label),
                (Layer::Photo, "Photo", Glyph::Photo),
                (Layer::Sticker, "Sticker", Glyph::Sticker),
            ]
            .map(|(layer, name, icon)| {
                let on = layer == self.layer;
                let fg = if on { t.ink } else { t.dim };
                self.action(cx, name, name, Cmd::Layer(layer), true)
                    .flex_1()
                    .min_w_0()
                    .px(px(2.))
                    .h(px(48.))
                    .role(Role::Tab)
                    .aria_selected(on)
                    .on_key_down(cx.listener(|_, event: &KeyDownEvent, w, cx| {
                        if !event.is_held && !event.keystroke.modifiers.modified() {
                            match event.keystroke.key.as_str() {
                                "right" => {
                                    w.focus_next(cx);
                                    cx.stop_propagation();
                                }
                                "left" => {
                                    w.focus_prev(cx);
                                    cx.stop_propagation();
                                }
                                _ => {}
                            }
                        }
                    }))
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
                            .text_size(px(11.5))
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
            .w_full()
            .min_w_0()
            .flex_none()
            .gap(px(10.))
            .child(
                row()
                    .w_full()
                    .min_w_0()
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
                el.child(div().w_full().min_w_0().child(self.badge.clone()))
                    .child(
                        self.hint("Up to 16 characters. Short labels stay readable in Explorer.")
                            .whitespace_normal(),
                    )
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
            .w_full()
            .min_w_0()
            .gap(px(13.))
            .flex_none()
            .child(label(if cover { "Photo cover" } else { "Stickers" }))
            .child(
                self.hint(if cover {
                    "Your photo fills the front of the folder."
                } else {
                    "Add emoji and images. Select a sticker on the canvas or in Layers."
                })
                .whitespace_normal(),
            )
            .child(
                row()
                    .w_full()
                    .min_w_0()
                    .flex_wrap()
                    .gap(px(6.))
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
                body = body.child(
                    self.hint(format!(
                        "{} / {MAX_STICKER_LAYERS} stickers. Remove one to add more.",
                        self.stickers().len()
                    ))
                    .whitespace_normal(),
                );
            }
            if let Some(picker) = &self.emoji_picker {
                body = body.child(picker.clone());
            }
        }
        if has && cover {
            let contain = self.design.cover_fit_mode.as_deref() == Some("contain");
            body = body
                .child(
                    self.button(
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
                    )
                    .w_full(),
                )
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
                        .w_full()
                        .min_w_0()
                        .flex_wrap()
                        .gap(px(4.))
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

    fn layers(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let text = self.badge.read(cx).value();
        let has_label = !text.is_empty() || self.design.text_overlay_data_url.is_some();
        let has_cover = self.design.custom_cover_data_url.is_some();
        let label_value = if !text.is_empty() {
            text.to_owned()
        } else if self.design.text_overlay_data_url.is_some() {
            "Image label".into()
        } else {
            "Empty".into()
        };
        let mut list = column().w_full().min_w_0().gap(px(4.)).flex_none().child(
            row()
                .w_full()
                .min_w_0()
                .justify_between()
                .child(label(self.tr("Layers")).font_weight(FontWeight::SEMIBOLD))
                .when(self.design_history.can_undo(), |row| {
                    row.child(
                        self.button(
                            cx,
                            "undo-design-layer",
                            "Undo",
                            Cmd::UndoDesign,
                            Style::Ghost,
                            true,
                        )
                        .h(px(26.)),
                    )
                }),
        );
        let eye_btn = |id: String, visible: bool, name: &'static str, layer: Layer| {
            self.action(
                cx,
                id,
                format!("{} {name}", if visible { "Hide" } else { "Show" }),
                Cmd::ToggleLayerVisibility(layer),
                true,
            )
            .size(px(26.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .tooltip(super::symbols_grid::caption(
                format!("{} {name}", if visible { "Hide" } else { "Show" }),
                t,
            ))
            .child(glyph(
                if visible { Glyph::Eye } else { Glyph::EyeOff },
                if visible { t.dim } else { t.warning },
                14.,
            ))
        };
        for (index, sticker) in self.stickers().iter().enumerate().rev() {
            let selected = self.layer == Layer::Sticker && self.active_sticker == Some(index);
            list = list.child(
                row()
                    .w_full()
                    .h(px(34.))
                    .px(px(6.))
                    .gap(px(4.))
                    .rounded(px(8.))
                    .bg(rgb(if selected { t.tint } else { t.surface }))
                    .border_1()
                    .border_color(rgb(if selected { t.accent } else { t.edge }))
                    .child(
                        self.action(
                            cx,
                            format!("layer-row-sticker-{index}"),
                            format!("Select {}", sticker.name),
                            Cmd::SelectSticker(index),
                            true,
                        )
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .border_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .aria_selected(selected)
                        .child(glyph(Glyph::Sticker, t.dim, 15.))
                        .child(label(&sticker.name).text_size(px(12.5)).truncate()),
                    )
                    .when(selected, |r| {
                        r.child(
                            self.action(
                                cx,
                                format!("layer-up-{index}"),
                                "Move sticker forward",
                                Cmd::ReorderSticker(true),
                                index + 1 < self.stickers().len(),
                            )
                            .size(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph(Glyph::ChevronUp, t.dim, 12.)),
                        )
                        .child(
                            self.action(
                                cx,
                                format!("layer-down-{index}"),
                                "Move sticker backward",
                                Cmd::ReorderSticker(false),
                                index > 0,
                            )
                            .size(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph(
                                Glyph::ChevronDown,
                                t.dim,
                                12.,
                            )),
                        )
                    })
                    .child(eye_btn(
                        format!("layer-eye-sticker-{index}"),
                        self.design.show_sticker,
                        "stickers",
                        Layer::Sticker,
                    )),
            );
        }
        for (layer, icon, title, value, exists, visible, remove_cmd) in [
            (
                Layer::Label,
                Glyph::Label,
                "Label",
                label_value,
                has_label,
                self.design.show_text,
                Some(Cmd::RemoveLabel),
            ),
            (
                Layer::Photo,
                Glyph::Photo,
                "Cover",
                if has_cover { "Added" } else { "Empty" }.into(),
                has_cover,
                self.design.show_cover,
                Some(Cmd::RemoveCover),
            ),
            (
                Layer::Color,
                Glyph::Paint,
                "Base",
                if self.design.gradient.is_some() {
                    "Gradient".to_owned()
                } else {
                    self.committed_color().hex
                },
                true,
                self.design.show_base,
                None,
            ),
        ] {
            let selected = self.layer == layer;
            list = list.child(
                row()
                    .w_full()
                    .h(px(34.))
                    .px(px(6.))
                    .gap(px(4.))
                    .rounded(px(8.))
                    .bg(rgb(if selected { t.tint } else { t.surface }))
                    .border_1()
                    .border_color(rgb(if selected { t.accent } else { t.edge }))
                    .child(
                        self.action(
                            cx,
                            format!("select-{layer:?}"),
                            format!("Edit {title}"),
                            Cmd::Layer(layer),
                            true,
                        )
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .border_0()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .aria_selected(selected)
                        .child(glyph(icon, t.dim, 15.))
                        .child(label(title).text_size(px(12.5)))
                        .child(
                            self.hint(value)
                                .text_size(px(11.5))
                                .flex_1()
                                .truncate()
                                .text_right(),
                        ),
                    )
                    .when(exists, |r| {
                        r.child(eye_btn(
                            format!("layer-eye-{layer:?}"),
                            visible,
                            title,
                            layer,
                        ))
                    })
                    .when_some(remove_cmd.filter(|_| exists), |r, cmd| {
                        r.child(
                            self.action(
                                cx,
                                format!("layer-remove-{layer:?}"),
                                format!("Remove {title}"),
                                cmd,
                                true,
                            )
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(glyph(Glyph::Trash, t.dim, 13.)),
                        )
                    }),
            );
        }
        list
    }

    pub(super) fn inspector(&self, cx: &Context<Self>, compact: bool) -> Div {
        let create = self.page == Page::Create;
        let can_reset = self.design.custom_cover_data_url.is_some()
            || !self.stickers().is_empty()
            || self.design.text_overlay_data_url.is_some()
            || !self.badge.read(cx).value().is_empty()
            || self.edit_origin.is_some();
        let mut fields = column()
            .w_full()
            .min_w_0()
            .gap(px(16.))
            .px(px(16.))
            .py(px(14.))
            .flex_none();
        if create {
            fields = fields
                .child(self.tools(cx))
                .child(self.layers(cx))
                .child(self.divider())
                .child(match self.layer {
                    Layer::Color => self.color_fields(cx),
                    Layer::Label => self.label_fields(cx),
                    Layer::Photo => self.image_fields(cx, true),
                    Layer::Sticker => self.image_fields(cx, false),
                })
                .when(self.arrange_layer(cx).is_some(), |body| {
                    body.child(
                        row()
                            .w_full()
                            .min_w_0()
                            .flex_wrap()
                            .gap(px(6.))
                            .justify_between()
                            .child(
                                self.hint("Select a value to enter exact numbers.")
                                    .whitespace_normal(),
                            )
                            .child(self.button(
                                cx,
                                "reset-placement",
                                "Reset placement",
                                Cmd::ResetPlacement,
                                Style::Ghost,
                                true,
                            )),
                    )
                });
        } else {
            fields = fields.child(self.color_fields(cx));
        }
        let title = row()
            .w_full()
            .min_w_0()
            .px(px(16.))
            .h(px(58.))
            .gap(px(8.))
            .flex_none()
            .justify_between()
            .child(
                heading(if create {
                    self.tr("Make an Icon")
                } else {
                    self.tr("Folder color")
                })
                .min_w_0()
                .truncate(),
            )
            .when(create && can_reset, |e| {
                e.child(self.button(
                    cx,
                    "reset",
                    self.tr("Start over"),
                    Cmd::NewDesign,
                    Style::Ghost,
                    true,
                ))
            });
        self.group()
            .w_full()
            .min_w_0()
            .when(!compact, |el| el.flex_1().h_full())
            .overflow_hidden()
            .child(title)
            .child(self.divider())
            .child(if compact {
                column()
                    .id(format!("fields-{create}-{:?}", self.layer))
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .flex_none()
                    .child(fields)
                    .into_any_element()
            } else {
                grid_scrollbar::viewport(
                    column()
                        .id(format!("fields-{create}-{:?}", self.layer))
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.ui_scrolls.inspector_fields)
                        .child(fields),
                    self.ui_scrolls.inspector_fields.clone(),
                    "inspector-fields-scrollbar",
                    self.theme,
                )
                .into_any_element()
            })
            .child(self.divider())
            .child({
                let origin = self.edit_origin.as_ref().filter(|_| create);
                let ready = self.preview_ready() && self.bridge.is_some() && !self.showing_before;
                column()
                    .w_full()
                    .min_w_0()
                    .px(px(16.))
                    .py(px(14.))
                    .flex_none()
                    .gap(px(6.))
                    .when_some(origin, |el, design| {
                        el.child(
                            self.hint(format!(
                                "Editing {} · Already-painted folders stay unchanged.",
                                design.name
                            ))
                            .whitespace_normal(),
                        )
                    })
                    .child({
                        let disabled_tip = if self.bridge.is_none() {
                            Some("Open a library to save icons.")
                        } else if self.showing_before {
                            Some("Switch back to Preview to save.")
                        } else if !ready {
                            Some("Finish loading the preview or exit placement editing to save.")
                        } else {
                            None
                        };
                        row()
                            .w_full()
                            .min_w_0()
                            .flex_wrap()
                            .gap(px(6.))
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
