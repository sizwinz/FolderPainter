use super::*;
use crate::{
    layout::{SYMBOL_GAP, SYMBOL_HEIGHT},
    symbols::{DARK_INK, LIGHT_INK, ROW_PITCH, Section, visible_symbols},
};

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
pub(super) fn caption(
    text: String,
    theme: Theme,
) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView {
    move |_, cx| cx.new(|_| Caption(text.clone(), theme)).into()
}

impl Studio {
    pub(super) fn collections_view(&self, short: bool, cx: &Context<Self>) -> Div {
        if self.page == Page::Packs
            && let Some(review) = self.pack_workspace(cx)
        {
            return review;
        }
        let section = self.symbols.section;
        let packs_count = self.pack_hub.installed.len();
        let packs_label = if packs_count > 0 {
            format!("{} · {packs_count}", self.tr("Installed Packs"))
        } else {
            self.tr("Installed Packs").to_owned()
        };
        let tabs = self
            .segmented()
            .id("catalog-sections")
            .role(Role::TabList)
            .flex_wrap()
            .children(
                [
                    (
                        "Community",
                        self.tr("Community").to_owned(),
                        Cmd::Go(Page::Community),
                        self.page == Page::Community,
                    ),
                    (
                        "Starter & Pack Artwork",
                        self.tr("Starter & Pack Artwork").to_owned(),
                        Cmd::Go(Page::Gallery),
                        self.page == Page::Gallery,
                    ),
                    (
                        "Symbols",
                        self.tr("Symbols").to_owned(),
                        Cmd::Section(Section::Symbols),
                        self.page == Page::Packs && section == Section::Symbols,
                    ),
                    (
                        "Installed Packs",
                        packs_label,
                        Cmd::Section(Section::Packs),
                        self.page == Page::Packs && section == Section::Packs,
                    ),
                ]
                .map(|(id, title, cmd, on)| {
                    let keyboard_cmd = cmd.clone();
                    self.button(
                        cx,
                        id,
                        title,
                        cmd,
                        if on { Style::Active } else { Style::Ghost },
                        true,
                    )
                    .role(Role::Tab)
                    .aria_selected(on)
                    .h(px(29.))
                    .on_key_down(cx.listener(
                        move |this, event: &KeyDownEvent, w, cx| {
                            if event.is_held || event.keystroke.modifiers.modified() {
                                return;
                            }
                            match event.keystroke.key.as_str() {
                                "enter" | "space" => {
                                    this.command(keyboard_cmd.clone(), w, cx);
                                    cx.stop_propagation();
                                }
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
                        },
                    ))
                }),
            );
        let header = row()
            .flex_none()
            .flex_wrap()
            .gap(px(10.))
            .justify_between()
            .px(px(19.))
            .pt(px(
                if short && self.page == Page::Packs && section == Section::Symbols {
                    4.
                } else {
                    14.
                },
            ))
            .child(heading(self.tr("Icons & Packs")))
            .child(tabs);
        let content = match self.page {
            Page::Community => self.community_view(cx),
            Page::Gallery => self.gallery_view(cx),
            _ => column()
                .when(section == Section::Symbols, |e| {
                    e.flex_1().min_h_0().overflow_hidden()
                })
                .when(section != Section::Symbols, |e| e.flex_none())
                .gap(px(12.))
                .px(px(19.))
                .py(px(if short && section == Section::Symbols {
                    4.
                } else {
                    19.
                }))
                .child(match section {
                    Section::Packs => self.packs_view(cx),
                    Section::Symbols => self.symbol_browser(short, cx),
                }),
        };
        let pinned = self.page == Page::Community
            || (self.page == Page::Packs && section == Section::Symbols);
        column()
            .when(pinned, |e| e.flex_1().min_h_0().overflow_hidden())
            .when(!pinned, |e| e.flex_none())
            .child(header)
            .child(content)
    }
    pub(super) fn catalog_notices(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut list = column().gap(px(13.)).flex_none().child(self.hint(
            "The included symbols work offline. Each saved symbol includes its original source and license.",
        ));
        for (title, notice) in catalog::license_notices() {
            list = list
                .child(self.divider())
                .child(label(title).font_weight(FontWeight::SEMIBOLD))
                .child(self.hint(notice).whitespace_normal());
        }
        let external_link = |id: &'static str, text: &'static str, url: &'static str| {
            div()
                .id(id)
                .role(Role::Link)
                .aria_label(text)
                .aria_description("Opens in your browser")
                .focusable()
                .tab_index(0)
                .cursor_pointer()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .px(px(6.))
                .py(px(2.))
                .rounded(px(6.))
                .border_1()
                .border_color(gpui::transparent_black())
                .text_size(px(12.5))
                .text_color(rgb(t.accent))
                .hover(move |s| s.bg(rgb(t.tint)).border_color(rgb(t.edge)))
                .focus_visible(move |s| s.border_color(rgb(t.focus)))
                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(url)))
                .on_key_down(cx.listener(move |_, event: &KeyDownEvent, _, cx| {
                    if !event.is_held
                        && !event.keystroke.modifiers.modified()
                        && matches!(event.keystroke.key.as_str(), "enter" | "space")
                    {
                        cx.open_url(url);
                        cx.stop_propagation();
                    }
                }))
                .child(text)
                .child(glyph(Glyph::External, t.accent, 12.))
        };
        struct CreditLink {
            id: &'static str,
            text: &'static str,
            url: &'static str,
        }
        struct CommunityCredit {
            title: &'static str,
            status: &'static str,
            links: &'static [CreditLink],
            detail: &'static str,
        }
        let community_sources = [
            CommunityCredit {
                title: "Sameera’s Folder Icons (sameerasw/folder-icons)",
                status: "CC0-1.0 · Approved via email (2026-12-16) · Fetched on demand from GitHub",
                links: &[
                    CreditLink {
                        id: "credit-link-sameera-repo",
                        text: "github.com/sameerasw/folder-icons",
                        url: "https://github.com/sameerasw/folder-icons",
                    },
                    CreditLink {
                        id: "credit-link-sameera-site",
                        text: "sameerasw.com/icons/categories",
                        url: "https://www.sameerasw.com/icons/categories",
                    },
                ],
                detail: "Credits: Sameera and community contributors (including Pyncro, FadeMind, PonkoKobo, akshayatam, Arnab11, chandrakant07-agr, and ionuttbara). Third-party brand logos remain subject to their owners’ trademarks.",
            },
            CommunityCredit {
                title: "Folder11 (icon11-community/Folder11 & Folder-Ico)",
                status: "No formal license · Personal-use upstream README · Redistribution permission pending",
                links: &[
                    CreditLink {
                        id: "credit-link-folder11-src",
                        text: "github.com/icon11-community/Folder11",
                        url: "https://github.com/icon11-community/Folder11",
                    },
                    CreditLink {
                        id: "credit-link-folder11-ico",
                        text: "github.com/icon11-community/Folder-Ico",
                        url: "https://github.com/icon11-community/Folder-Ico",
                    },
                ],
                detail: "Credits: JangOetama, nouvist, iop666, and 60+ contributors listed in Folder11.json. Not bundled in FolderPainter and not exportable inside .folderpack archives. Underlying logos belong to their respective owners.",
            },
            CommunityCredit {
                title: "Minecraft11 (dalps/minecraft11)",
                status: "CC0-1.0 · Unofficial fan pack · Mojang textures disclaimer",
                links: &[
                    CreditLink {
                        id: "credit-link-minecraft11-repo",
                        text: "github.com/dalps/minecraft11",
                        url: "https://github.com/dalps/minecraft11",
                    },
                    CreditLink {
                        id: "credit-link-minecraft11-site",
                        text: "dalp.io",
                        url: "https://dalp.io",
                    },
                ],
                detail: "Credits: Federico Dal Pio Luogo (dalps). Underlying Minecraft textures belong to Mojang Studios. Not bundled in FolderPainter and not exportable inside .folderpack archives.",
            },
        ];
        list = list
            .child(self.divider())
            .child(heading("Community Gallery"))
            .child(
                self.hint(
                    "Community icons are not bundled with FolderPainter. When you opt into a source in Icons & Packs → Community, icons are fetched directly from their public GitHub repositories.",
                )
                .whitespace_normal(),
            );
        for source in community_sources {
            let mut link_row = row().flex_wrap().gap(px(6.)).child(self.hint("Source:"));
            for link in source.links {
                link_row = link_row.child(external_link(link.id, link.text, link.url));
            }
            list = list
                .child(self.divider())
                .child(label(source.title).font_weight(FontWeight::SEMIBOLD))
                .child(
                    self.hint(source.status)
                        .text_color(rgb(t.accent))
                        .whitespace_normal(),
                )
                .child(link_row)
                .child(self.hint(source.detail).whitespace_normal());
        }
        list
    }
    fn symbol_browser(&self, short: bool, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let s = &self.symbols;
        let shell = column()
            .gap(px(if short { 4. } else { 11. }))
            .flex_1()
            .min_h_0()
            .overflow_hidden();
        let max_controls_h: gpui::Length = gpui::relative(if short { 0.42 } else { 0.60 }).into();
        let wrap_controls = |el: Stateful<Div>| {
            grid_scrollbar::capped_viewport(
                el,
                self.ui_scrolls.symbol_controls.clone(),
                "symbol-controls-scrollbar",
                max_controls_h,
                t,
            )
        };
        let mut controls = column()
            .id("symbol-grid-controls")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.ui_scrolls.symbol_controls)
            .gap(px(11.))
            .child(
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
            controls = controls.child(choices);
        }
        if let Choice::Symbol(selected) = &self.choice {
            controls = controls.child(self.symbol_options(cx, selected));
        }
        if s.task.is_some() && s.total == 0 {
            return shell
                .child(wrap_controls(controls))
                .child(self.hint("Finding offline symbols…").py(px(21.)));
        }
        if let Some(err) = &s.error {
            controls = controls.child(
                row()
                    .flex_wrap()
                    .child(self.hint(err).text_color(rgb(t.warning)))
                    .child(self.button(
                        cx,
                        "retry-symbols",
                        "Try again",
                        Cmd::RetrySymbols,
                        Style::Normal,
                        true,
                    )),
            );
            if s.total == 0 {
                return shell.child(wrap_controls(controls));
            }
        }
        if s.total == 0 {
            return shell.child(wrap_controls(controls)).child(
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
        controls = controls.child(self.hint(format!("{} · Offline", s.total)));
        let total = s.total;
        let revision = s.revision;
        let columns = usize::from(s.grid.columns);
        let start_row = s.window.start / columns;
        let window = start_row * columns..s.window.end.min(total);
        let tiles = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(start_row as f32 * ROW_PITCH))
            .grid()
            .grid_cols(s.grid.columns)
            .gap(px(SYMBOL_GAP))
            .children(window.map(|index| {
                let Some((icon, graphic)) = s.tile(index) else {
                    return div()
                        .rounded(px(9.))
                        .bg(rgb(t.surface))
                        .h(px(SYMBOL_HEIGHT))
                        .into_any_element();
                };
                let active =
                    matches!(&self.choice,Choice::Symbol(selected) if selected.icon.id==icon.id);
                let id = icon.id.clone();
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
                .min_w_0()
                .w_full()
                .rounded(px(9.))
                .h(px(SYMBOL_HEIGHT))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if !event.is_held
                        && !event.keystroke.modifiers.modified()
                        && matches!(event.keystroke.key.as_str(), "enter" | "space")
                    {
                        this.command(Cmd::SelectSymbol(id.clone()), window, cx);
                        cx.stop_propagation();
                    }
                }))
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
                .into_any_element()
            }));
        let view = cx.weak_entity();
        // The measurable child spans the entire result set, even while chunks
        // are loading. Native wheel inertia and the inner grid's scroll bounds
        // therefore never depend on a network call, raster speed, or page size.
        let spacer = div()
            .relative()
            .w_full()
            .h(px(total.div_ceil(columns) as f32 * ROW_PITCH - SYMBOL_GAP))
            .child(tiles);
        let scroll = s.scroll.clone();
        // A tracked GPUI div does not pass child bounds to this callback.
        // Measure on an untracked child *inside* the clipped scroll viewport.
        let measured_grid = div()
            .flex_none()
            .w_full()
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(grid) = bounds.first() else {
                    return;
                };
                let clip = window.content_mask().bounds;
                let range = visible_symbols(
                    f32::from(clip.top() - grid.top()),
                    f32::from(clip.bottom() - grid.top()),
                    columns,
                    total,
                );
                if !view
                    .read_with(cx, |this, _| {
                        this.symbols.revision == revision && this.symbols.window != range
                    })
                    .unwrap_or(false)
                {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| {
                        this.update_symbol_window(revision, range, cx)
                    })
                    .ok();
                });
            })
            .child(spacer);
        let grid = div()
            .id("offline-symbol-grid")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&s.scroll)
            .role(Role::List)
            .focusable()
            .tab_index(0)
            .aria_label("Offline symbols")
            .on_key_down(cx.listener(move |_, event: &KeyDownEvent, _, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let mut position = scroll.offset();
                let limit = -scroll.max_offset().y;
                let step = (scroll.bounds().size.height - px(ROW_PITCH)).max(px(ROW_PITCH));
                position.y = match event.keystroke.key.as_str() {
                    "pageup" => (position.y + step).min(px(0.)),
                    "pagedown" => (position.y - step).max(limit),
                    "home" => px(0.),
                    "end" => limit,
                    _ => return,
                };
                scroll.set_offset(position);
                cx.notify();
                cx.stop_propagation();
            }))
            .child(measured_grid);
        shell
            .child(wrap_controls(controls))
            .child(grid_scrollbar::viewport(
                grid,
                s.scroll.clone(),
                "offline-symbols-scrollbar",
                t,
            ))
    }

    fn symbol_options(&self, cx: &Context<Self>, selected: &Symbol) -> Div {
        let t = self.theme;
        let mut colors = row().flex_wrap().gap(px(3.));
        for (index, preset) in self.presets.iter().enumerate() {
            let active = !self.using_windows_accent && preset.hex == selected.color.hex;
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
        if let Some(accent) = &self.windows_accent {
            let active = self.using_windows_accent && accent.hex == selected.color.hex;
            colors = colors.child(
                self.action(
                    cx,
                    "base-windows-accent",
                    format!("Folder color: Windows Accent {}", accent.hex),
                    Cmd::SelectWindowsAccent,
                    true,
                )
                .tooltip(caption(format!("Windows Accent · {}", accent.hex), t))
                .flex_none()
                .size(px(26.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .aria_selected(active)
                .when(active, |e| e.border_color(rgb(t.ink)))
                .child(div().size(px(18.)).rounded_full().bg(hsla(
                    accent.hue / 360.,
                    accent.saturation,
                    accent.lightness,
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
                        self.tr("Save to My Icons"),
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
