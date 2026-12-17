use super::*;
use folderpainter_lib::native_bridge::community_gallery::personal::{
    PersonalAccess, PersonalCatalog, PersonalPreview, Provider,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Open(Provider),
    Sameera,
    Notice,
    Original(usize),
    OptIn(bool),
    Load,
    Page(usize),
    Preview(usize),
    Keep,
}

#[derive(Default)]
pub(crate) struct State {
    pub(super) provider: Option<Provider>,
    pub(super) query: Option<Entity<TextInput>>,
    notice: bool,
    access: Option<PersonalAccess>,
    catalog: Option<PersonalCatalog>,
    offset: usize,
    preview: Option<(Arc<PersonalPreview>, Picture)>,
}

impl Studio {
    pub(crate) fn current_personal_selection(&self, selected: &Arc<PersonalPreview>) -> bool {
        self.page == Page::Community
            && self.personal_community.provider == Some(selected.item().provider())
            && self.personal_community.access.is_some_and(|a| a.opted_in)
            && self
                .personal_community
                .preview
                .as_ref()
                .is_some_and(|(p, _)| Arc::ptr_eq(selected, p))
    }

    pub(crate) fn command_personal_community(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.page != Page::Community {
            return;
        }
        if let Action::Sameera = action {
            if self.viewing_sameera() {
                return;
            }
            self.personal_community = State::default();
            self.open_community(cx);
            return;
        }
        if let Action::Open(provider) = action {
            if self.personal_community.provider == Some(provider) {
                return;
            }
            self.close_community_thumbnails();
            self.community.selected = None;
            let query = cx.new(|cx| TextInput::new("Search this source", "", cx));
            query.update(cx, |field, cx| {
                field.set_label(format!("Search {}", provider.label()), cx);
                field.set_dark(self.theme.dark, cx);
            });
            cx.subscribe(&query, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Changed) {
                    this.personal_community.offset = 0;
                    this.personal_community.preview = None;
                    cx.notify();
                }
            })
            .detach();
            self.personal_community = State {
                provider: Some(provider),
                query: Some(query),
                ..State::default()
            };
            self.run(
                "Checking source settings…",
                false,
                cx,
                move |bridge| bridge.personal_community_access(provider),
                |this, access, _| this.personal_community.access = Some(access),
            );
            return;
        }
        let state = &mut self.personal_community;
        let Some(provider) = state.provider else {
            return;
        };
        let permitted = state.access.as_ref().is_some_and(|access| access.opted_in);
        match action {
            Action::Open(_) | Action::Sameera => {}
            Action::Notice => {
                state.notice = !state.notice;
                cx.notify();
            }
            Action::Original(index) if permitted => {
                if let Some(item) = state
                    .catalog
                    .as_ref()
                    .and_then(|catalog| catalog.items.get(index))
                {
                    cx.open_url(&item.exact_source_url());
                }
            }
            Action::OptIn(enabled) => {
                state.preview = None;
                self.run(
                    "Updating this source…",
                    false,
                    cx,
                    move |bridge| bridge.set_personal_community_enabled(provider, enabled),
                    move |this, access, _| {
                        this.personal_community.access = Some(access);
                        if !enabled {
                            this.personal_community.catalog = None;
                        }
                    },
                );
            }
            Action::Load if permitted => {
                state.preview = None;
                self.run(
                    "Loading source index…",
                    false,
                    cx,
                    move |bridge| bridge.load_personal_catalog(provider),
                    |this, catalog, _| {
                        this.personal_community.catalog = Some(catalog);
                        this.personal_community.offset = 0;
                    },
                );
            }
            Action::Page(offset) => {
                if state
                    .catalog
                    .as_ref()
                    .is_some_and(|catalog| offset < catalog.items.len())
                {
                    state.offset = offset;
                    state.preview = None;
                    cx.notify();
                }
            }
            Action::Preview(index) if permitted => {
                let Some(item) = state
                    .catalog
                    .as_ref()
                    .and_then(|catalog| catalog.items.get(index))
                    .cloned()
                else {
                    return;
                };
                state.preview = None;
                self.run(
                    "Downloading one icon…",
                    false,
                    cx,
                    move |bridge| {
                        let preview = bridge.prepare_personal_icon(&item)?;
                        let picture = Picture::rgba(preview.pixels().clone());
                        Ok((Arc::new(preview), picture))
                    },
                    |this, (preview, tile), cx| {
                        if this.page != Page::Community
                            || this.personal_community.provider != Some(preview.item().provider())
                        {
                            return;
                        }
                        this.choice = Choice::PersonalArtwork(preview.clone());
                        this.personal_community.preview = Some((preview, tile));
                        this.refresh_preview(cx);
                    },
                );
            }
            Action::Keep if permitted => {
                let Some((preview, _)) = state.preview.as_ref() else {
                    return;
                };
                let preview = Arc::clone(preview);
                self.run(
                    "Keeping this icon privately…",
                    false,
                    cx,
                    move |bridge| bridge.save_personal_icon(&preview),
                    |this, _, _| {
                        this.notice = Notice::Good("Saved to My Icons with source credit.".into())
                    },
                );
            }
            _ => {}
        }
    }

    /// All three sources share one Community workspace. Switching source only
    /// checks its local preference; the user requests that source's pinned
    /// index and individual artwork separately.
    pub(super) fn community_sources(&self, cx: &Context<Self>) -> Div {
        let active = self.personal_community.provider;
        let mut tabs = self
            .segmented()
            .id("community-sources")
            .role(Role::TabList)
            .flex_wrap();
        for (id, name, action, selected) in [
            (
                "community-sameera",
                "Sameera",
                Action::Sameera,
                active.is_none(),
            ),
            (
                "community-folder11",
                Provider::Folder11.label(),
                Action::Open(Provider::Folder11),
                active == Some(Provider::Folder11),
            ),
            (
                "community-minecraft11",
                Provider::Minecraft11.label(),
                Action::Open(Provider::Minecraft11),
                active == Some(Provider::Minecraft11),
            ),
        ] {
            tabs = tabs.child(
                self.personal_control(
                    cx,
                    id,
                    name,
                    action,
                    if selected {
                        Style::Active
                    } else {
                        Style::Ghost
                    },
                    true,
                )
                .h(px(30.))
                .role(Role::Tab)
                .aria_selected(selected),
            );
        }
        row().flex_wrap().child(self.hint("Source")).child(tabs)
    }

    fn personal_control(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        title: impl Into<String>,
        action: Action,
        style: Style,
        enabled: bool,
    ) -> Stateful<Div> {
        let enabled = enabled && self.busy.is_none();
        self.button(
            cx,
            id,
            title,
            Cmd::PersonalCommunity(action),
            style,
            enabled,
        )
        .when(enabled, |el| {
            el.on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                if !event.is_held
                    && !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "enter" | "space")
                {
                    this.command(Cmd::PersonalCommunity(action), w, cx);
                    cx.stop_propagation();
                }
            }))
        })
    }

    pub(super) fn personal_community_view(&self, cx: &Context<Self>) -> Div {
        let state = &self.personal_community;
        let Some(provider) = state.provider else {
            return column();
        };
        let mut panel = column().flex_none().gap(px(10.));
        let Some(access) = &state.access else {
            return panel.child(self.hint("Reading source preferences…"));
        };
        let permitted = access.opted_in;
        let mut bar = row()
            .justify_between()
            .flex_wrap()
            .child(label(provider.label()).font_weight(FontWeight::SEMIBOLD));
        if permitted {
            bar = bar.child(self.personal_control(
                cx,
                "source-notice",
                "Learn more",
                Action::Notice,
                Style::Ghost,
                true,
            ));
        }
        panel = panel.child(bar);
        if !permitted || state.notice {
            panel = panel.child(self.hint(provider.notice())).child(row().child(
                self.personal_control(
                    cx,
                    "source-consent",
                    if permitted {
                        "Disable this source"
                    } else {
                        "I understand · enable source"
                    },
                    Action::OptIn(!permitted),
                    Style::Normal,
                    true,
                ),
            ));
        }
        if !permitted {
            return panel;
        }
        let Some(catalog) = &state.catalog else {
            return panel.child(self.hint("Load the source index to browse names. Artwork is requested only when you select an icon."))
                .child(row().child(self.personal_control(cx,"source-load","Load catalog",Action::Load,Style::Normal,true)));
        };
        if let Some(field) = &state.query {
            panel = panel.child(field.clone());
        }
        let filter = state
            .query
            .as_ref()
            .map(|q| q.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let items = catalog
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                filter.is_empty()
                    || item.name().to_lowercase().contains(&filter)
                    || item.category().to_lowercase().contains(&filter)
                    || item
                        .tags()
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&filter))
            })
            .collect::<Vec<_>>();
        if items.is_empty() {
            return panel.child(self.hint("No matching icons. Try another name."));
        }
        let grid = self.community.grid;
        let offset = state
            .offset
            .min((items.len() - 1) / grid.capacity * grid.capacity);
        let end = (offset + grid.capacity).min(items.len());
        panel = panel.child(
            row()
                .justify_between()
                .flex_wrap()
                .child(self.hint(format!("{}–{} of {} icons", offset + 1, end, items.len())))
                .when(offset > 0 || end < items.len(), |el| {
                    el.child(
                        row()
                            .child(self.personal_control(
                                cx,
                                "personal-prev",
                                "Previous",
                                Action::Page(offset.saturating_sub(grid.capacity)),
                                Style::Ghost,
                                offset > 0,
                            ))
                            .child(self.personal_control(
                                cx,
                                "personal-next",
                                "Next",
                                Action::Page(end),
                                Style::Ghost,
                                end < items.len(),
                            )),
                    )
                }),
        );
        let t = self.theme;
        panel.child(
            div()
                .grid()
                .grid_cols(grid.columns)
                .gap(px(layout::COMMUNITY_GAP))
                .w_full()
                .children(items[offset..end].iter().map(|&(index, item)| {
                    let image = state
                        .preview
                        .as_ref()
                        .filter(|(p, _)| p.item().id() == item.id())
                        .map(|(_, image)| image);
                    let selected = image.is_some();
                    let caption =
                        format!("{} · {} · {}", item.name(), item.category(), item.author());
                    let mut tile = column()
                        .min_w_0()
                        .w_full()
                        .h(px(layout::COMMUNITY_TILE_HEIGHT))
                        .items_center()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(if selected {
                            gpui::Hsla::from(rgb(t.accent))
                        } else {
                            gpui::transparent_black()
                        })
                        .bg(rgb(if selected { t.tint } else { t.surface }))
                        .gap(px(0.))
                        .pb(px(4.))
                        .child(
                            self.action(
                                cx,
                                ("personal-preview", index),
                                format!("Preview {caption}"),
                                Cmd::PersonalCommunity(Action::Preview(index)),
                                true,
                            )
                            .when(self.busy.is_none(), |el| {
                                el.on_key_down(cx.listener(
                                    move |this, event: &KeyDownEvent, _, cx| {
                                        if !event.is_held
                                            && !event.keystroke.modifiers.modified()
                                            && matches!(
                                                event.keystroke.key.as_str(),
                                                "enter" | "space"
                                            )
                                        {
                                            this.command_personal_community(
                                                Action::Preview(index),
                                                cx,
                                            );
                                            cx.stop_propagation();
                                        }
                                    },
                                ))
                            })
                            .tooltip(super::symbols_grid::caption(caption, t))
                            .aria_selected(selected)
                            .w_full()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(3.))
                            .px(px(4.))
                            .child(
                                div()
                                    .size(px(57.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when_some(image, |e, i| e.child(img(i.clone()).size_full()))
                                    .when(!selected, |e| e.child(glyph(Glyph::Folder, t.dim, 29.))),
                            )
                            .child(
                                label(item.name())
                                    .text_size(px(13.))
                                    .line_height(px(15.))
                                    .text_center()
                                    .line_clamp(2),
                            ),
                        );
                    if selected {
                        tile = tile.child(
                            row()
                                .gap(px(2.))
                                .child(
                                    self.personal_control(
                                        cx,
                                        ("personal-keep", index),
                                        "Save",
                                        Action::Keep,
                                        Style::Ghost,
                                        true,
                                    )
                                    .h(px(28.))
                                    .aria_label(format!("Save {} to My Icons", item.name())),
                                )
                                .child(
                                    self.personal_control(
                                        cx,
                                        ("personal-original", index),
                                        "Original",
                                        Action::Original(index),
                                        Style::Ghost,
                                        true,
                                    )
                                    .h(px(28.))
                                    .aria_label(format!("View original {}", item.name())),
                                ),
                        );
                    } else {
                        tile = tile.child(self.hint("Select to load").text_size(px(10.)));
                    }
                    tile
                })),
        )
    }
}
