use super::*;
use gpui::{
    Div, ElementId, ExternalPaths, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Role, Stateful, WindowAppearance, canvas, div, fill, hsla, img, point,
    rgb,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
pub struct Theme {
    dark: bool,
    canvas: u32,
    panel: u32,
    soft: u32,
    ink: u32,
    dim: u32,
    edge: u32,
    focus: u32,
    primary: u32,
    primary_text: u32,
    tint: u32,
    accent: u32,
    success: u32,
    warning: u32,
}

impl Theme {
    pub fn new(dark: bool, contrast: bool) -> Self {
        if dark {
            Self {
                dark,
                canvas: 0x121519,
                panel: 0x1c2026,
                soft: 0x282d36,
                ink: 0xf4f6fa,
                dim: 0xb8c0cd,
                edge: 0x383f4a,
                focus: if contrast { 0xffdb72 } else { 0x9dc7ff },
                primary: 0x93bcff,
                primary_text: 0x10264a,
                tint: 0x263c5f,
                accent: 0xa9ccff,
                success: 0x7ce2bb,
                warning: 0xffca84,
            }
        } else {
            Self {
                dark,
                canvas: 0xf4f6fa,
                panel: 0xffffff,
                soft: 0xeef2f7,
                ink: 0x172235,
                dim: 0x506078,
                edge: 0xd8dfe9,
                focus: if contrast { 0x080d19 } else { 0x2158bd },
                primary: 0x245ccd,
                primary_text: 0xffffff,
                tint: 0xe6efff,
                accent: 0x174fac,
                success: 0x09664c,
                warning: 0x94470c,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Normal,
    Ghost,
    Active,
    Primary,
}

fn row() -> Div {
    div().flex().flex_row().items_center().gap(px(8.)).min_w_0()
}
fn column() -> Div {
    div().flex().flex_col().gap(px(12.)).min_w_0()
}
fn label(s: impl Into<String>) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(s.into())
}
fn heading(s: &'static str) -> Div {
    div()
        .text_size(px(21.))
        .line_height(px(28.))
        .font_weight(FontWeight::BOLD)
        .child(s)
}

impl Studio {
    fn hint(&self, s: impl Into<String>) -> Div {
        div()
            .text_size(px(13.))
            .line_height(px(19.))
            .text_color(rgb(self.theme.dim))
            .child(s.into())
    }
    fn card(&self) -> Div {
        column()
            .flex_none()
            .bg(rgb(self.theme.panel))
            .border_1()
            .border_color(rgb(self.theme.edge))
            .rounded(px(15.))
            .p(px(16.))
    }
    fn action(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        name: impl Into<String>,
        cmd: Cmd,
        enabled: bool,
    ) -> Stateful<Div> {
        let t = self.theme;
        let enabled = enabled && (self.busy.is_none() || matches!(cmd, Cmd::Cancel));
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name.into())
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(t.edge))
            .when(enabled, |el| {
                el.focusable()
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(move |s| s.border_color(rgb(t.dim)).opacity(0.88))
                    .focus_visible(move |s| s.border_2().border_color(rgb(t.focus)))
                    .active(|s| s.opacity(0.78))
                    .on_click(cx.listener(move |this, _, w, cx| this.command(cmd.clone(), w, cx)))
            })
            .when(!enabled, |el| el.opacity(0.6))
    }

    fn button(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        name: impl Into<String>,
        cmd: Cmd,
        style: Style,
        enabled: bool,
    ) -> Stateful<Div> {
        let text = name.into();
        let t = self.theme;
        let (bg, fg, border) = match style {
            Style::Normal => (t.panel, t.ink, t.edge),
            Style::Ghost => (t.panel, t.dim, t.panel),
            Style::Active => (t.tint, t.accent, t.accent),
            Style::Primary => (t.primary, t.primary_text, t.primary),
        };
        self.action(cx, id, text.clone(), cmd, enabled)
            .flex_none()
            .h(px(35.))
            .px(px(11.))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(bg))
            .border_color(rgb(border))
            .text_color(rgb(fg))
            .whitespace_nowrap()
            .child(label(text))
    }

    fn nav(&self, cx: &Context<Self>, compact: bool) -> Div {
        let t = self.theme;
        let tab = |page: Page| {
            self.button(
                cx,
                page.name(),
                page.name(),
                Cmd::Go(page),
                if page == self.page {
                    Style::Active
                } else {
                    Style::Ghost
                },
                self.bridge.is_some() || matches!(page, Page::Colors | Page::Create),
            )
            .aria_selected(page == self.page)
            .role(Role::Tab)
            .px(px(if compact { 8. } else { 12. }))
        };
        let brand = row().child(img(self.logo.clone()).size(px(30.))).child(
            div()
                .text_size(px(17.))
                .font_weight(FontWeight::BOLD)
                .child("FolderPainter"),
        );
        let tabs = row().gap(px(4.)).children(
            [Page::Colors, Page::Create, Page::Library, Page::Packs]
                .into_iter()
                .map(tab),
        );
        let more = row()
            .gap(px(4.))
            .child(tab(Page::History))
            .child(tab(Page::Settings));
        let header = div()
            .flex_none()
            .px(px(if compact { 12. } else { 20. }))
            .py(px(10.))
            .bg(rgb(t.panel))
            .border_b_1()
            .border_color(rgb(t.edge));
        if compact {
            header
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(row().justify_between().child(brand).child(more))
                .child(tabs)
        } else {
            header
                .flex()
                .items_center()
                .justify_between()
                .child(brand)
                .child(tabs)
                .child(more)
        }
    }

    fn selector(&self, cx: &Context<Self>, compact: bool) -> Div {
        let choose = self
            .button(
                cx,
                "choose",
                if self.target.is_some() {
                    "Change folder"
                } else {
                    "Choose folder"
                },
                Cmd::Pick(Pick::Destination),
                if self.target.is_none() {
                    Style::Primary
                } else {
                    Style::Normal
                },
                self.bridge.is_some(),
            )
            .aria_keyshortcuts("Control+O");
        let mut content = column().gap(px(2.)).min_w_0().flex_1();
        if let Some(target) = &self.target {
            content = content
                .child(label(target.name()).truncate())
                .child(self.hint(target.path.to_string_lossy()).truncate());
        } else {
            content = content.child(label("Where should this icon go?")).child(
                self.hint(if compact {
                    "Preview only"
                } else {
                    "Choose a folder or drop one here. Nothing changes until you confirm."
                })
                .truncate(),
            );
        }
        row()
            .flex_none()
            .px(px(if compact { 12. } else { 22. }))
            .py(px(10.))
            .gap(px(12.))
            .child(
                img(self.prior.as_ref().unwrap_or(&self.default_icon).clone())
                    .size(px(38.))
                    .flex_none(),
            )
            .child(content)
            .when(self.target.is_some(), |el| {
                el.child(self.button(cx, "clear", "Clear", Cmd::ClearTarget, Style::Normal, true))
            })
            .child(choose)
    }

    fn controls(&self, cx: &Context<Self>, compact: bool) -> Div {
        let t = self.theme;
        let can = self.can_change() && self.target.is_some();
        let mut controls = column().gap(px(10.)).flex_none();
        if let Some(target) = &self.target {
            controls = controls
                .child(label("Apply to"))
                .child(
                    row()
                        .flex_wrap()
                        .child(
                            self.button(
                                cx,
                                "single",
                                "This folder",
                                Cmd::ToggleRecursive,
                                if target.recursive {
                                    Style::Normal
                                } else {
                                    Style::Active
                                },
                                target.recursive,
                            )
                            .aria_selected(!target.recursive),
                        )
                        .child(
                            self.button(
                                cx,
                                "recursive",
                                "+ Subfolders",
                                Cmd::ToggleRecursive,
                                if target.recursive {
                                    Style::Active
                                } else {
                                    Style::Normal
                                },
                                !target.recursive,
                            )
                            .aria_selected(target.recursive),
                        ),
                )
                .child(self.hint(target.scope()))
                .child(
                    self.button(
                        cx,
                        "portable",
                        if self.portable {
                            "✓ Copy icon into folder"
                        } else {
                            "Copy icon into folder"
                        },
                        Cmd::TogglePortable,
                        if self.portable {
                            Style::Active
                        } else {
                            Style::Normal
                        },
                        true,
                    )
                    .aria_selected(self.portable),
                )
                .child(self.hint(if self.portable {
                    "A local copy travels with the folder."
                } else {
                    "Keep the icon in the preview library."
                }))
                .when(target.design_json.is_some(), |el| {
                    el.child(self.button(
                        cx,
                        "edit-current",
                        "Edit current design",
                        Cmd::EditCurrent,
                        Style::Normal,
                        true,
                    ))
                })
                .when(target.current_png.is_some() || target.recursive, |el| {
                    el.child(self.button(
                        cx,
                        "default",
                        "Restore default…",
                        Cmd::Restore,
                        Style::Ghost,
                        can,
                    ))
                });
        } else if !compact {
            controls = controls.child(self.hint(
                "Try as many designs as you like. The default scope is just the selected folder.",
            ));
        }
        controls.when(!cfg!(windows), |el| {
            el.child(
                self.hint("Preview on this device. Painting and Undo require Windows.")
                    .text_color(rgb(t.warning)),
            )
        })
    }
    fn preview_pane(&self, cx: &Context<Self>, compact: bool) -> Div {
        let t = self.theme;
        let icon_size = if compact { 86. } else { 142. };
        let area = column()
            .items_center()
            .justify_center()
            .gap(px(3.))
            .rounded(px(13.))
            .bg(rgb(t.soft))
            .p(px(12.))
            .flex_1()
            .child(
                div()
                    .size(px(icon_size))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(self.preview.clone(), |el, p| el.child(img(p).size_full()))
                    .when(self.preview.is_none(), |el| {
                        el.child(self.hint(if self.preview_job.is_some() {
                            "Rendering…"
                        } else {
                            "No preview"
                        }))
                    }),
            )
            .child(label(self.choice.label()).text_center().line_clamp(2));
        let prior = self
            .prior
            .clone()
            .unwrap_or_else(|| self.default_icon.clone());
        let before = row().child(img(prior).size(px(36.)).flex_none()).child(
            column()
                .flex_1()
                .gap(px(1.))
                .child(label(if self.target.is_some() {
                    "Current icon"
                } else {
                    "Sample icon"
                }))
                .child(
                    self.hint(
                        self.target
                            .as_ref()
                            .map_or("Windows default".to_owned(), |p| p.name()),
                    )
                    .truncate(),
                ),
        );
        let panel = self.card().gap(px(12.)).child(
            row().justify_between().child(label("Live preview")).child(
                self.hint(if self.target.is_none() {
                    "Preview only"
                } else {
                    "After painting"
                })
                .text_color(rgb(t.accent)),
            ),
        );
        if compact {
            panel.child(
                row()
                    .items_start()
                    .child(column().flex_1().child(area).child(before))
                    .child(self.controls(cx, true).flex_1()),
            )
        } else {
            panel
                .child(area)
                .child(before)
                .child(div().h(px(1.)).bg(rgb(t.edge)))
                .child(self.controls(cx, false))
        }
    }

    fn footer(&self, cx: &Context<Self>, compact: bool) -> Div {
        let t = self.theme;
        let can = self.can_change() && self.target.is_some() && self.preview.is_some();
        let message = self.busy.unwrap_or_else(|| self.notice.text());
        let ink = match &self.notice {
            _ if self.busy.is_some() => t.dim,
            Notice::Good(_) => t.success,
            Notice::Warn(_) => t.warning,
            Notice::Hint(_) => t.dim,
        };
        let undo = self
            .history
            .as_ref()
            .and_then(|h| h.last_undo.as_ref())
            .filter(|e| !e.is_legacy_unrecoverable);
        let n = self.target.as_ref().map_or(0, |t| t.folders);
        let label = if n < 2 {
            "Paint folder…".to_owned()
        } else {
            format!("Paint {n} folders…")
        };
        let info = row()
            .flex_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .line_clamp(2)
                    .text_color(rgb(ink))
                    .child(message.to_owned()),
            )
            .when(self.busy.is_none(), |el| {
                el.child(self.button(
                    cx,
                    "details",
                    "Details",
                    Cmd::ShowNotice,
                    Style::Ghost,
                    true,
                ))
            });
        let buttons = row()
            .flex_none()
            .when(self.can_cancel, |el| {
                el.child(self.button(cx, "stop", "Cancel", Cmd::Cancel, Style::Normal, true))
            })
            .when(self.busy.is_none() && self.bridge.is_none(), |el| {
                el.child(self.button(cx, "reopen", "Retry", Cmd::Reopen, Style::Normal, true))
            })
            .when_some(undo, |el, e| {
                el.child(
                    self.button(
                        cx,
                        "undo",
                        "Undo…",
                        Cmd::Undo(e.id.clone()),
                        Style::Normal,
                        self.can_change(),
                    )
                    .aria_description(e.folder_path.clone()),
                )
            })
            .child(
                self.button(cx, "paint", label, Cmd::Paint, Style::Primary, can)
                    .h(px(41.))
                    .px(px(19.))
                    .aria_keyshortcuts("Control+Enter"),
            );
        row()
            .flex_none()
            .px(px(if compact { 12. } else { 20. }))
            .py(px(11.))
            .bg(rgb(t.panel))
            .border_t_1()
            .border_color(rgb(t.edge))
            .child(info)
            .child(buttons)
    }

    fn slider(&self, cx: &Context<Self>, ch: Channel) -> Div {
        let t = self.theme;
        let value = ch.read(&self.design);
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
                let progress = ((value - min) as f32 / (max - min) as f32).clamp(0., 1.);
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
        let position = move |x: Pixels| {
            let b = geometry.get();
            let fraction =
                (f32::from(x - b.origin.x) - 8.) / (f32::from(b.size.width) - 16.).max(1.);
            min + ((max - min) as f32 * fraction.clamp(0., 1.)).round() as i32
        };
        let down = position.clone();
        let track = div()
            .id(format!("slider-{ch:?}"))
            .role(Role::Slider)
            .focusable()
            .tab_index(0)
            .aria_label(ch.label())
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
                    this.slider = Some(ch);
                    this.set_channel(ch, down(e.position.x), cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.dragging() && this.slider == Some(ch) {
                    this.set_channel(ch, position(e.position.x), cx);
                }
            }))
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let step = if e.keystroke.modifiers.shift { 10 } else { 1 };
                let value = ch.read(&this.design);
                let v = match e.keystroke.key.as_str() {
                    "left" | "down" => value - step,
                    "right" | "up" => value + step,
                    "home" => min,
                    "end" => max,
                    _ => return,
                };
                this.set_channel(ch, v, cx);
                cx.stop_propagation();
            }))
            .child(bar);
        row()
            .child(self.hint(ch.label()).w(px(76.)).flex_none())
            .child(track)
            .child(
                label(format!("{value}{}", ch.unit()))
                    .w(px(54.))
                    .text_right(),
            )
    }

    fn swatches(&self, cx: &Context<Self>, dense: bool) -> Div {
        let t = self.theme;
        let mut cells = row().flex_wrap().gap(px(if dense { 7. } else { 9. }));
        for (i, p) in self.presets.iter().enumerate() {
            let selected = self.design.hue == p.hue
                && self.design.saturation == p.saturation
                && self.design.lightness == p.lightness;
            let name = p.name.split_whitespace().next().unwrap_or("Color");
            let mut button = self
                .action(cx, ("preset", i), p.name.clone(), Cmd::SelectColor(i), true)
                .aria_selected(selected)
                .bg(rgb(if selected { t.tint } else { t.panel }))
                .border_color(rgb(if selected { t.accent } else { t.edge }))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .relative()
                .w(px(if dense { 42. } else { 81. }))
                .h(px(if dense { 42. } else { 81. }));
            if let Some(pic) = self.swatches.get(i) {
                button = button.child(img(pic.clone()).size(px(if dense { 31. } else { 50. })));
            } else {
                button = button.child(div().rounded_full().size(px(22.)).bg(hsla(
                    p.hue / 360.,
                    p.saturation,
                    p.lightness,
                    1.,
                )));
            }
            if !dense {
                button = button.child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .child(name.to_owned()),
                );
            }
            if selected {
                button = button.child(
                    div()
                        .absolute()
                        .right(px(2.))
                        .top(px(2.))
                        .bg(rgb(t.primary))
                        .text_color(rgb(t.primary_text))
                        .size(px(16.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .child("✓"),
                );
            }
            cells = cells.child(button);
        }
        cells
    }

    fn mixer(&self, cx: &Context<Self>) -> Div {
        self.card()
            .gap(px(5.))
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .child(label("Mix a color"))
                    .child(
                        row()
                            .child(div().w(px(123.)).child(self.hex.clone()))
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

    fn colors(&self, cx: &Context<Self>) -> Div {
        column()
            .gap(px(14.))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(heading("Pick a color"))
                    .child(self.button(
                        cx,
                        "save-color",
                        "Save to My Icons",
                        Cmd::Save,
                        Style::Normal,
                        self.preview.is_some() && self.bridge.is_some(),
                    )),
            )
            .child(self.card().child(self.swatches(cx, false)))
            .child(self.mixer(cx))
    }

    fn designer(&self, cx: &Context<Self>) -> Div {
        let cover = self.design.custom_cover_data_url.is_some();
        let sticker = self.design.sticker_data_url.is_some();
        let text_layer =
            self.design.text_overlay_data_url.is_some() || !self.badge.read(cx).value().is_empty();
        let fit = self.design.cover_fit_mode.as_deref() == Some("contain");
        column()
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .child(heading("Create an icon"))
                    .child(
                        row()
                            .child(self.button(
                                cx,
                                "reset",
                                "Start over",
                                Cmd::NewDesign,
                                Style::Normal,
                                cover || sticker || text_layer,
                            ))
                            .child(self.button(
                                cx,
                                "save-design",
                                "Save to My Icons",
                                Cmd::Save,
                                Style::Normal,
                                self.preview.is_some() && self.bridge.is_some(),
                            )),
                    ),
            )
            .child(
                self.card()
                    .child(label("Base color"))
                    .child(self.swatches(cx, true)),
            )
            .child(
                self.card()
                    .child(
                        row()
                            .flex_wrap()
                            .justify_between()
                            .child(label("Text or emoji"))
                            .when(text_layer, |el| {
                                el.child(self.button(
                                    cx,
                                    "clear-badge",
                                    "Remove",
                                    Cmd::RemoveLabel,
                                    Style::Normal,
                                    true,
                                ))
                            }),
                    )
                    .child(self.badge.clone())
                    .child(
                        self.hint(
                            "Use up to 16 characters. Short labels stay legible in Explorer.",
                        ),
                    ),
            )
            .child(
                self.card()
                    .child(
                        row()
                            .flex_wrap()
                            .justify_between()
                            .child(label("Photo cover"))
                            .child(
                                row()
                                    .child(self.button(
                                        cx,
                                        "cover",
                                        if cover {
                                            "Replace photo"
                                        } else {
                                            "Choose photo"
                                        },
                                        Cmd::Pick(Pick::Cover),
                                        Style::Normal,
                                        true,
                                    ))
                                    .when(cover, |el| {
                                        el.child(self.button(
                                            cx,
                                            "remove-cover",
                                            "Remove",
                                            Cmd::RemoveCover,
                                            Style::Ghost,
                                            true,
                                        ))
                                    }),
                            ),
                    )
                    .when(cover, |el| {
                        el.child(self.button(
                            cx,
                            "fit",
                            if fit {
                                "Fit: contain · switch to fill"
                            } else {
                                "Fit: fill · switch to contain"
                            },
                            Cmd::ToggleFit,
                            Style::Normal,
                            true,
                        ))
                        .children(
                            [Channel::CoverSize, Channel::CoverX, Channel::CoverY]
                                .into_iter()
                                .map(|ch| self.slider(cx, ch)),
                        )
                    }),
            )
            .child(
                self.card()
                    .child(
                        row()
                            .flex_wrap()
                            .justify_between()
                            .child(label("Sticker"))
                            .child(
                                row()
                                    .child(self.button(
                                        cx,
                                        "sticker",
                                        if sticker {
                                            "Replace sticker"
                                        } else {
                                            "Choose sticker"
                                        },
                                        Cmd::Pick(Pick::Sticker),
                                        Style::Normal,
                                        true,
                                    ))
                                    .when(sticker, |el| {
                                        el.child(self.button(
                                            cx,
                                            "remove-sticker",
                                            "Remove",
                                            Cmd::RemoveSticker,
                                            Style::Ghost,
                                            true,
                                        ))
                                    }),
                            ),
                    )
                    .when(sticker, |el| {
                        el.child(self.button(
                            cx,
                            "tint",
                            if self.design.sticker_tint_hex.is_some() {
                                "Remove tint"
                            } else {
                                "Tint white"
                            },
                            Cmd::ToggleTint,
                            Style::Normal,
                            true,
                        ))
                        .children(
                            [
                                Channel::StickerSize,
                                Channel::StickerX,
                                Channel::StickerY,
                                Channel::Opacity,
                            ]
                            .into_iter()
                            .map(|ch| self.slider(cx, ch)),
                        )
                    }),
            )
            .child(self.mixer(cx))
    }

    fn library_view(&self, cx: &Context<Self>) -> Div {
        let lib = &self.library;
        let t = self.theme;
        let query = self.search.read(cx).value().trim().to_lowercase();
        let filtered = lib
            .icons
            .iter()
            .enumerate()
            .filter(|(_, i)| i.display_name.to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        let pages = filtered.len().div_ceil(PAGE_SIZE);
        let page = lib.page.min(pages.saturating_sub(1));
        let mut filters = row().flex_wrap();
        for (tag, name, filter) in [
            ("all", "All", Filter::All),
            ("starred", "Favorites", Filter::Favorites),
            ("recent", "Recent", Filter::Recent),
        ] {
            filters = filters.child(
                self.button(
                    cx,
                    tag,
                    name,
                    Cmd::Filter(filter.clone()),
                    if lib.filter == filter {
                        Style::Active
                    } else {
                        Style::Normal
                    },
                    true,
                )
                .aria_selected(lib.filter == filter),
            );
        }
        for (ix, c) in lib.collections.iter().enumerate() {
            let f = Filter::Collection(c.id.clone());
            filters = filters.child(
                self.button(
                    cx,
                    ("collection", ix),
                    format!("{} · {}", c.name, c.icon_count),
                    Cmd::Filter(f.clone()),
                    if lib.filter == f {
                        Style::Active
                    } else {
                        Style::Normal
                    },
                    true,
                )
                .aria_selected(lib.filter == f)
                .max_w(px(210.))
                .overflow_hidden(),
            );
        }
        let mut cards = row().flex_wrap().items_start().gap(px(10.));
        for &(ix, icon) in filtered.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
            let selected = matches!(&self.choice,Choice::Saved{id,..} if id==&icon.id);
            let mut tile = self
                .action(
                    cx,
                    ("icon", ix),
                    icon.display_name.clone(),
                    Cmd::ChooseIcon(ix),
                    icon.file_exists,
                )
                .aria_selected(selected)
                .bg(rgb(if selected { t.tint } else { t.panel }))
                .border_color(rgb(if selected { t.accent } else { t.panel }))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .w_full()
                .h(px(108.))
                .px(px(6.));
            if let Some(png) = icon.preview_data_url.as_deref().and_then(from_url) {
                tile = tile.child(img(png).size(px(60.)));
            } else {
                tile = tile.child(self.hint("No preview"));
            }
            tile = tile.child(
                label(if icon.file_exists {
                    icon.display_name.clone()
                } else {
                    "File missing".into()
                })
                .w_full()
                .text_center()
                .line_clamp(2),
            );
            let star = self
                .button(
                    cx,
                    ("star", ix),
                    if icon.is_favorite { "★" } else { "☆" },
                    Cmd::Favorite(ix),
                    Style::Normal,
                    true,
                )
                .aria_label(if icon.is_favorite {
                    "Remove from favorites"
                } else {
                    "Add to favorites"
                })
                .px(px(8.))
                .aria_selected(icon.is_favorite);
            let mut card = self
                .card()
                .w(px(142.))
                .gap(px(5.))
                .p(px(7.))
                .child(tile)
                .child(row().justify_between().child(star).when(
                    icon.design_json.is_some(),
                    |el| {
                        el.child(
                            self.button(
                                cx,
                                ("edit", ix),
                                "Edit copy",
                                Cmd::EditIcon(ix),
                                Style::Normal,
                                icon.file_exists,
                            )
                            .px(px(7.)),
                        )
                    },
                ));
            if selected {
                card = card.child(self.hint("✓ Selected").text_color(rgb(t.accent)));
            }
            cards = cards.child(card);
        }
        let import_dir = if self.settings.default_import_recursive {
            "Import tree…"
        } else {
            "Import folder…"
        };
        column()
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(heading("My Icons"))
                    .child(
                        row()
                            .child(self.button(
                                cx,
                                "import-file",
                                "Import files…",
                                Cmd::Pick(Pick::Import),
                                Style::Normal,
                                true,
                            ))
                            .child(self.button(
                                cx,
                                "import-dir",
                                import_dir,
                                Cmd::Pick(Pick::ImportDirectory),
                                Style::Normal,
                                true,
                            )),
                    ),
            )
            .child(
                self.hint("Import ICO, PNG, JPG, BMP or WebP. Your original files stay in place."),
            )
            .child(self.search.clone())
            .child(filters)
            .when(filtered.is_empty(), |el| {
                el.child(
                    self.card()
                        .child(label(if query.is_empty() && lib.filter == Filter::All {
                            "No saved icons yet"
                        } else {
                            "No matching icons"
                        }))
                        .child(
                            self.hint(
                                "Try another filter, save a color, or install an offline pack.",
                            ),
                        )
                        .child(self.button(
                            cx,
                            "browse",
                            "Browse packs",
                            Cmd::Go(Page::Packs),
                            Style::Normal,
                            true,
                        )),
                )
            })
            .when(pages > 1, |el| {
                el.child(
                    row()
                        .justify_between()
                        .child(self.button(
                            cx,
                            "prev-page",
                            "Previous",
                            Cmd::LibraryPage(page.saturating_sub(1)),
                            Style::Normal,
                            page > 0,
                        ))
                        .child(self.hint(format!("Page {} of {pages}", page + 1)))
                        .child(self.button(
                            cx,
                            "next-page",
                            "Next",
                            Cmd::LibraryPage(page + 1),
                            Style::Normal,
                            page + 1 < pages,
                        )),
                )
            })
            .child(cards)
    }

    fn packs_view(&self, cx: &Context<Self>) -> Div {
        let mut body = column()
            .child(heading("Icons & Packs"))
            .child(self.hint("Install built-in packs locally, then choose a design in My Icons."));
        for (ix, p) in self.packs.items.iter().enumerate() {
            let installed = p.installed_version.is_some() && !p.update_available;
            let card = self
                .card()
                .child(
                    row()
                        .items_start()
                        .when_some(from_url(&p.preview_data_url), |el, pic| {
                            el.child(img(pic).size(px(60.)).flex_none())
                        })
                        .child(
                            column()
                                .flex_1()
                                .gap(px(4.))
                                .child(label(&p.name))
                                .child(self.hint(&p.description))
                                .child(self.hint(format!(
                                    "{} icons · {} · {}",
                                    p.icon_count, p.author_name, p.license_id
                                ))),
                        ),
                )
                .child(self.button(
                    cx,
                    ("pack", ix),
                    if installed {
                        "Open My Icons"
                    } else if p.update_available {
                        "Update pack"
                    } else {
                        "Install pack"
                    },
                    if installed {
                        Cmd::Go(Page::Library)
                    } else {
                        Cmd::Install(p.id.clone())
                    },
                    Style::Normal,
                    true,
                ));
            body = body.child(card);
        }
        for (i, collection) in self.packs.offline.iter().enumerate() {
            let mut section = self
                .card()
                .child(label(collection.title.clone()))
                .child(self.hint(format!(
                    "{} downloaded icons · Select to save to My Icons",
                    collection.icons.len()
                )));
            for (j, icon) in collection.icons.iter().enumerate() {
                let id = format!("offline-{i}-{j}");
                section = section.child(
                    row()
                        .when_some(
                            icon.preview_data_url.as_deref().and_then(from_url),
                            |el, pic| el.child(img(pic).size(px(38.))),
                        )
                        .child(label(icon.name.clone()).flex_1().truncate())
                        .child(self.button(
                            cx,
                            id,
                            "Save",
                            Cmd::OfflineIcon(collection.collection_id.clone(), icon.id.clone()),
                            Style::Normal,
                            true,
                        )),
                );
            }
            body = body.child(section);
        }
        body.child(
            self.hint("Offline only in this preview. No provider or update requests are sent."),
        )
    }

    fn history_view(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut body = column().child(
            row()
                .justify_between()
                .flex_wrap()
                .child(heading("History"))
                .child(self.button(cx, "reload", "Refresh", Cmd::Reload, Style::Normal, true)),
        );
        let Some(history) = &self.history else {
            return body.child(self.hint("History is unavailable. Try Refresh."));
        };
        if let Some(message) = &history.storage_warning {
            body = body.child(self.hint(message).text_color(rgb(t.warning)));
        }
        for (i, e) in history.interrupted_operations.iter().enumerate() {
            body = body.child(
                self.card()
                    .child(label("Interrupted operation").text_color(rgb(t.warning)))
                    .child(self.hint(&e.root_folder_path))
                    .child(self.hint(format!(
                        "{} of {} recorded. Check the destination first.",
                        e.applied_items, e.total_items
                    )))
                    .child(self.button(
                        cx,
                        ("keep", i),
                        "Review recorded changes…",
                        Cmd::Recover(e.id.clone()),
                        Style::Normal,
                        cfg!(windows),
                    )),
            );
        }
        if let Some(last) = history.last_redo.as_ref() {
            body = body.child(
                self.card()
                    .child(label("Available to redo"))
                    .child(self.hint(&last.folder_path))
                    .child(self.button(
                        cx,
                        "redo",
                        "Redo…",
                        Cmd::Redo,
                        Style::Normal,
                        self.can_change() && history.can_redo,
                    )),
            );
        }
        if history.undo_stack.is_empty() {
            body=body.child(self.card().child(label("No changes to undo")).child(self.hint("Paint a folder to start your preview history. It stays separate from the installed app.")));
        }
        for (index, item) in history.undo_stack.iter().enumerate() {
            let action = if item.action_type == "restore" {
                "Restored default"
            } else {
                "Painted"
            };
            body = body.child(
                self.card()
                    .child(
                        row()
                            .child(
                                column()
                                    .flex_1()
                                    .gap(px(3.))
                                    .child(label(&item.folder_name).truncate())
                                    .child(self.hint(format!(
                                        "{action} · {} · {}",
                                        count(item.affected_count as usize),
                                        item.status.replace('_', " ")
                                    ))),
                            )
                            .child(self.button(
                                cx,
                                ("undo-item", index),
                                "Undo…",
                                Cmd::Undo(item.id.clone()),
                                Style::Normal,
                                self.can_change() && !item.is_legacy_unrecoverable,
                            )),
                    )
                    .child(self.hint(&item.folder_path))
                    .when(item.is_legacy_unrecoverable, |el| {
                        el.child(self.hint("This legacy change cannot be undone."))
                    }),
            );
        }
        body
    }
    fn settings_view(&self, cx: &Context<Self>) -> Div {
        let settings = &self.settings;
        let mut appearance = row().flex_wrap();
        for (id, name) in [("system", "System"), ("light", "Light"), ("dark", "Dark")] {
            let active = settings.theme == id;
            appearance = appearance.child(
                self.button(
                    cx,
                    id,
                    name,
                    Cmd::Theme(id),
                    if active { Style::Active } else { Style::Normal },
                    true,
                )
                .aria_selected(active),
            );
        }
        let toggle = |id: &'static str, name: &str, value: bool, cmd| {
            self.button(
                cx,
                id,
                format!("{}  {name}", if value { "✓" } else { "○" }),
                cmd,
                if value { Style::Active } else { Style::Normal },
                true,
            )
            .aria_selected(value)
        };
        column().child(heading("Settings"))
            .child(self.card().child(label("Appearance")).child(appearance)
                .child(toggle("contrast","High contrast focus",settings.high_contrast_focus,Cmd::FocusContrast)))
            .child(self.card().child(label("Import to My Icons"))
                .child(toggle("duplicates","Skip duplicates",settings.default_skip_duplicates,Cmd::SkipDuplicates))
                .child(toggle("import-tree","Import from subfolders",settings.default_import_recursive,Cmd::ImportRecursive))
                .child(self.hint("This only affects imports. Painting always starts with one selected folder.")))
            .child(self.card().child(label("Native preview · Offline"))
                .child(self.hint("This preview uses its own library and history. Folder changes are real. No Explorer menu, provider or update settings are changed in the stable app."))
                .child(self.hint("Ctrl+O: choose a folder · Ctrl+Enter: review painting · Ctrl+H: History · Tab: move focus")))
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = match self.settings.theme.as_str() {
            "light" => false,
            "dark" => true,
            _ => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        self.theme = Theme::new(dark, self.settings.high_contrast_focus);
        let t = self.theme;
        for field in [&self.hex, &self.badge, &self.search] {
            field.update(cx, |input, cx| input.set_dark(t.dark, cx));
        }
        let width = f32::from(window.viewport_size().width);
        let compact = width < 805.;
        let page = match self.page {
            Page::Colors => self.colors(cx),
            Page::Create => self.designer(cx),
            Page::Library => self.library_view(cx),
            Page::Packs => self.packs_view(cx),
            Page::History => self.history_view(cx),
            Page::Settings => self.settings_view(cx),
        };
        let pane = self.preview_pane(cx, compact);
        let mut content = row()
            .items_start()
            .flex_1()
            .min_h_0()
            .px(px(if compact { 12. } else { 22. }))
            .gap(px(20.));
        if compact {
            content = content.child(
                column()
                    .id(format!("stack-{}", self.page.name()))
                    .size_full()
                    .overflow_y_scroll()
                    .pb(px(20.))
                    .child(pane)
                    .child(page),
            );
        } else {
            content = content
                .child(
                    column()
                        .id(format!("screen-{}", self.page.name()))
                        .flex_1()
                        .h_full()
                        .overflow_y_scroll()
                        .pb(px(20.))
                        .child(page),
                )
                .child(
                    column()
                        .id("preview")
                        .w(px(if width < 990. { 302. } else { 322. }))
                        .flex_none()
                        .h_full()
                        .overflow_y_scroll()
                        .pb(px(20.))
                        .child(pane),
                );
        }
        div()
            .id("studio")
            .role(Role::Application)
            .aria_label("FolderPainter")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(t.canvas))
            .text_color(rgb(t.ink))
            .text_size(px(14.))
            .line_height(px(20.))
            .when(cfg!(windows), |el| el.font_family("Segoe UI"))
            .on_action(cx.listener(|_, _: &Next, w, cx| w.focus_next(cx)))
            .on_action(cx.listener(|_, _: &Previous, w, cx| w.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &ChooseFolder, w, cx| {
                this.command(Cmd::Pick(Pick::Destination), w, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowHistory, w, cx| {
                this.command(Cmd::Go(Page::History), w, cx)
            }))
            .on_action(cx.listener(|this, _: &ReviewPaint, w, cx| this.command(Cmd::Paint, w, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.slider = None),
            )
            .drag_over::<ExternalPaths>(move |s, _, _, _| {
                s.bg(rgb(t.tint)).border_2().border_color(rgb(t.focus))
            })
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if this.busy.is_some() {
                    return;
                }
                match paths.paths() {
                    [path] => this.select_target(path.clone(), false, cx),
                    _ => {
                        this.clear_target();
                        this.notice = Notice::Warn(
                            "Drop one destination folder. Use My Icons to import files.".into(),
                        );
                        cx.notify();
                    }
                }
            }))
            .child(self.nav(cx, width < 865.))
            .child(self.selector(cx, compact))
            .child(content)
            .child(self.footer(cx, compact))
    }
}
