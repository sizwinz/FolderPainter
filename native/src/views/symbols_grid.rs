use super::*;
use crate::symbols::{DARK_INK, LIGHT_INK, PER_PAGE, Section};

struct Caption(String, Theme);
impl Render for Caption {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.1;
        div()
            .max_w(px(285.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(7.))
            .border_1()
            .border_color(rgb(t.hover))
            .bg(rgb(t.panel))
            .text_color(rgb(t.ink))
            .text_size(px(13.))
            .line_height(px(18.))
            .child(self.0.clone())
    }
}
fn caption(text: String, theme: Theme) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    move |_, cx| cx.new(|_| Caption(text.clone(), theme)).into()
}

impl Studio {
    pub(super) fn collections_view(&self, cx: &Context<Self>) -> Div {
        if let Some(review) = self.pack_workspace(cx) {
            return review;
        }
        let selected = self.symbols.section;
        let tabs = self.segmented().children(
            [
                (Section::Symbols, "Symbols"),
                (Section::Packs, "Packs"),
                (Section::Notices, "Credits"),
            ]
            .map(|(section, title)| {
                let on = section == selected;
                self.button(
                    cx,
                    title,
                    title,
                    Cmd::Section(section),
                    if on { Style::Active } else { Style::Ghost },
                    true,
                )
                .aria_selected(on)
                .h(px(29.))
            }),
        );
        let mut body = column().flex_none().gap(px(12.)).p(px(19.)).child(
            row()
                .justify_between()
                .flex_wrap()
                .child(heading("Icons & Packs"))
                .child(tabs),
        );
        body = body.child(match selected {
            Section::Packs => self.packs_view(cx),
            Section::Symbols => self.symbol_browser(cx),
            Section::Notices => self.catalog_notices(),
        });
        body
    }
    fn catalog_notices(&self) -> Div {
        let mut list=column().gap(px(13.)).flex_none()
            .child(self.hint("The included symbols work offline. Each saved symbol includes its original source and license."));
        for (title, notice) in catalog::license_notices() {
            list = list
                .child(self.divider())
                .child(label(title).font_weight(FontWeight::SEMIBOLD))
                .child(self.hint(notice));
        }
        list
    }
    fn symbol_browser(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let s = &self.symbols;
        let mut body = column().gap(px(11.)).flex_none().child(
            row()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(self.symbol_query.clone()))
                .child(
                    self.button(
                        cx,
                        "categories",
                        s.category.as_deref().unwrap_or("Categories"),
                        Cmd::SymbolFilters,
                        if s.expanded || s.category.is_some() {
                            Style::Active
                        } else {
                            Style::Normal
                        },
                        !s.categories.is_empty(),
                    )
                    .h(px(38.))
                    .child(glyph(Glyph::Chevron, t.dim, 14.)),
                ),
        );
        if s.expanded {
            let mut choices = row().flex_wrap().gap(px(4.));
            for (i, category) in std::iter::once(None)
                .chain(s.categories.iter().map(Some))
                .enumerate()
            {
                let active = category == s.category.as_ref();
                choices = choices.child(
                    self.button(
                        cx,
                        ("category", i),
                        category.map_or("All categories", String::as_str),
                        Cmd::SymbolCategory(category.cloned()),
                        if active { Style::Active } else { Style::Ghost },
                        true,
                    )
                    .aria_selected(active),
                );
            }
            body = body.child(choices);
        }
        if let Choice::Symbol(selected) = &self.choice {
            body = body.child(self.symbol_options(cx, selected));
        }
        if s.task.is_some() {
            return body.child(self.hint("Finding offline symbols…").py(px(21.)));
        }
        if let Some(err) = &s.error {
            return body
                .child(self.hint(err).text_color(rgb(t.warning)))
                .child(self.button(
                    cx,
                    "retry-symbols",
                    "Try again",
                    Cmd::SymbolPage(0),
                    Style::Normal,
                    true,
                ));
        }
        if s.tiles.is_empty() {
            return body.child(
                column()
                    .py(px(26.))
                    .items_center()
                    .child(label("No matching symbols"))
                    .child(self.button(
                        cx,
                        "reset-symbols",
                        "Clear search and filters",
                        Cmd::ResetSymbols,
                        Style::Normal,
                        true,
                    )),
            );
        }
        let pages = s.total.div_ceil(PER_PAGE);
        let start = s.page * PER_PAGE + 1;
        let end = start + s.tiles.len() - 1;
        body = body.child(
            row()
                .justify_between()
                .flex_wrap()
                .child(self.hint(format!("{start}–{end} of {} · Offline", s.total)))
                .child(
                    row()
                        .gap(px(5.))
                        .child(
                            self.button(
                                cx,
                                "prev-symbols",
                                "Previous",
                                Cmd::SymbolPage(s.page.saturating_sub(1)),
                                Style::Normal,
                                s.page > 0,
                            )
                            .h(px(29.)),
                        )
                        .child(
                            self.button(
                                cx,
                                "next-symbols",
                                "Next",
                                Cmd::SymbolPage(s.page + 1),
                                Style::Normal,
                                s.page + 1 < pages,
                            )
                            .h(px(29.)),
                        ),
                ),
        );
        let tiles =
            row()
                .gap(px(6.))
                .flex_wrap()
                .children(s.tiles.iter().map(|(icon, graphic)| {
                let active =
                    matches!(&self.choice,Choice::Symbol(selected) if selected.icon.id==icon.id);
                self.action(
                    cx,
                    format!("sym-{}", icon.id),
                    format!("{} · {}", icon.name, icon.source),
                    Cmd::SelectSymbol(icon.id.clone()),
                    true,
                )
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .tooltip(caption(format!("{} · {}", icon.name, icon.source), t))
                .flex_grow(1.)
                .rounded(px(9.))
                .w(px(78.))
                .max_w(px(102.))
                .h(px(66.))
                .bg(rgb(t.surface))
                .when(active, |el| el.bg(rgb(t.tint)).border_color(rgb(t.accent)))
                .aria_selected(active)
                .child(img(graphic.clone()).size(px(26.)))
                .child(
                    self.hint(&icon.name)
                        .text_size(px(11.))
                        .line_height(px(15.))
                        .w_full()
                        .px(px(4.))
                        .text_center()
                        .truncate(),
                )
            }));
        body.child(tiles)
    }

    fn symbol_options(&self, cx: &Context<Self>, selected: &Symbol) -> Div {
        let t = self.theme;
        let mut colors = row().flex_wrap().gap(px(3.));
        for (index, preset) in self.presets.iter().enumerate() {
            let active = preset.hex == selected.color.hex;
            colors = colors.child(
                self.action(
                    cx,
                    ("base", index),
                    format!("Folder color: {}", preset.name),
                    Cmd::SelectColor(index),
                    true,
                )
                .tooltip(caption(format!("{} · {}", preset.name, preset.hex), t))
                .flex_none()
                .size(px(26.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .aria_selected(active)
                .when(active, |e| e.border_color(rgb(t.ink)))
                .child(div().size(px(18.)).rounded_full().bg(hsla(
                    preset.hue / 360.,
                    preset.saturation,
                    preset.lightness,
                    1.,
                ))),
            );
        }
        let ink = self
            .segmented()
            .children(
                [(LIGHT_INK, "White"), (DARK_INK, "Dark")].map(|(color, label)| {
                    let selected = color == selected.ink;
                    self.button(
                        cx,
                        label,
                        label,
                        Cmd::SymbolInk(color),
                        if selected {
                            Style::Active
                        } else {
                            Style::Ghost
                        },
                        true,
                    )
                    .aria_selected(selected)
                    .h(px(25.))
                }),
            );
        column()
            .flex_none()
            .gap(px(7.))
            .py(px(8.))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        column()
                            .gap(px(1.))
                            .flex_1()
                            .child(
                                label(&selected.icon.name)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate(),
                            )
                            .child(self.hint(selected.icon.attribution()).text_size(px(12.))),
                    )
                    .child(self.button(
                        cx,
                        "save-symbol",
                        "Save to My Icons",
                        Cmd::Save,
                        Style::Normal,
                        self.preview_ready() && !self.showing_before && self.bridge.is_some(),
                    )),
            )
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .child(self.hint(format!("Folder · {}", selected.color.name)))
                    .child(row().child(self.hint("Symbol")).child(ink)),
            )
            .child(colors)
            .child(self.divider().mt(px(5.)))
    }
}
