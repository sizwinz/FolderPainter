use super::*;
use crate::community_gallery::{Action, Review};
use folderpainter_core::native_bridge::community_gallery as source;

fn activated(event: &KeyDownEvent) -> bool {
    !event.is_held
        && !event.keystroke.modifiers.modified()
        && matches!(event.keystroke.key.as_str(), "enter" | "space")
}

fn bytes_label(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

impl Studio {
    pub(crate) fn viewing_sameera(&self) -> bool {
        #[cfg(feature = "personal-community-testing")]
        {
            self.personal_community.provider.is_none()
        }
        #[cfg(not(feature = "personal-community-testing"))]
        {
            true
        }
    }

    fn community_button(
        &self,
        cx: &Context<Self>,
        id: impl Into<ElementId>,
        text: impl Into<String>,
        action: Action,
        style: Style,
        enabled: bool,
    ) -> Stateful<Div> {
        let enabled = enabled && self.busy.is_none();
        self.button(cx, id, text, Cmd::Community(action), style, enabled)
            .when(enabled, |el| {
                el.on_key_down(cx.listener(move |this, event, w, cx| {
                    if activated(event) {
                        this.command(Cmd::Community(action), w, cx);
                        cx.stop_propagation();
                    }
                }))
            })
    }

    fn community_review(&self, cx: &Context<Self>, review: Review) -> Div {
        let (title, explanation, confirm) = match review {
            Review::LearnMore => (
                "About Community icons",
                format!(
                    "{} reviewed Sameera icons. {} {} Visible Sameera previews load automatically from GitHub and are cached for offline use.",
                    self.community.page.as_ref().map_or(0, |p| p.reviewed_total),
                    source::SAMEERA_CREDIT,
                    if cfg!(feature = "personal-community-testing") {
                        "Use the source selector to browse Folder11 or Minecraft11 for personal testing. Their artwork is not bundled or exportable."
                    } else {
                        "Folder11 and Minecraft11 aren’t included in this build."
                    }
                ),
                "Done",
            ),
            Review::SaveOffline(group, icons, bytes) => (
                "Save this collection offline?",
                format!(
                    "{icons} reviewed icons from {} · up to {}. Already downloaded icons are kept. Nothing is added to My Icons or applied to a folder.",
                    group.title(),
                    bytes_label(bytes)
                ),
                "Download collection",
            ),
        };
        column()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(11.))
            .bg(rgb(self.theme.tint))
            .child(label(title))
            .child(self.hint(explanation))
            .child(
                row()
                    .flex_wrap()
                    .child(self.community_button(
                        cx,
                        "community-confirm",
                        confirm,
                        if matches!(review, Review::LearnMore) {
                            Action::Dismiss
                        } else {
                            Action::Confirm
                        },
                        Style::Primary,
                        true,
                    ))
                    .when(!matches!(review, Review::LearnMore), |el| {
                        el.child(self.community_button(
                            cx,
                            "community-cancel",
                            "Cancel",
                            Action::Dismiss,
                            Style::Normal,
                            true,
                        ))
                    }),
            )
    }

    pub(super) fn community_view(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let state = &self.community;
        let mut main = column().gap(px(13.)).flex_none().p(px(20.)).child(
            column()
                .gap(px(4.))
                .child(heading("Community icons"))
                .child(self.hint(if self.viewing_sameera() {
                    "Select an icon to apply it. Save or view the original from its tile."
                } else {
                    "Select one icon, then apply it directly. Saving to My Icons is optional."
                })),
        );
        #[cfg(feature = "personal-community-testing")]
        {
            main = main.child(self.community_sources(cx));
            if !self.viewing_sameera() {
                return main.child(self.personal_community_view(cx));
            }
        }
        let Some(page) = state.page.as_ref() else {
            return main
                .child(
                    self.hint(
                        state
                            .error
                            .as_deref()
                            .unwrap_or("Opening the reviewed catalog locally…"),
                    ),
                )
                .when(state.error.is_some(), |el| {
                    el.child(self.community_button(
                        cx,
                        "community-retry-initial",
                        "Try again",
                        Action::ReloadLocal,
                        Style::Normal,
                        true,
                    ))
                });
        };
        let online = !page.access.hidden;
        let loading = state.load.is_some();
        main = main.child(
            row()
                .justify_between()
                .flex_wrap()
                .child(self.hint(format!(
                    "Sameera’s Folder Icons · {} icons",
                    page.reviewed_total
                )))
                .child(self.community_button(
                    cx,
                    "community-learn-more",
                    "Learn more",
                    Action::LearnMore,
                    Style::Ghost,
                    true,
                )),
        );
        if let Some(review) = state.review {
            main = main.child(self.community_review(cx, review));
            if matches!(review, Review::LearnMore) {
                main = main.child(
                    row()
                        .flex_wrap()
                        .child(self.community_button(
                            cx,
                            "community-source",
                            "GitHub source",
                            Action::Source,
                            Style::Ghost,
                            true,
                        ))
                        .child(self.community_button(
                            cx,
                            "community-license",
                            "CC0 notice",
                            Action::License,
                            Style::Ghost,
                            true,
                        ))
                        .when(page.access.hidden, |e| {
                            e.child(self.community_button(
                                cx,
                                "community-unhide",
                                "Show online icons",
                                Action::ShowOnline,
                                Style::Normal,
                                true,
                            ))
                        }),
                );
            }
        }
        let mut groups = row().gap(px(5.)).flex_wrap().child(
            self.community_button(
                cx,
                "community-group-all",
                format!("All categories ({})", page.groups.len()),
                Action::SelectGroup(None),
                if state.group.is_none() {
                    Style::Active
                } else {
                    Style::Ghost
                },
                true,
            )
            .aria_selected(state.group.is_none()),
        );
        for category in &page.groups {
            let active = state.group == Some(category.group);
            groups = groups.child(
                self.community_button(
                    cx,
                    format!("community-group-{}", category.group.id()),
                    format!("{} · {}", category.group.title(), category.icons),
                    Action::SelectGroup(Some(category.group)),
                    if active { Style::Active } else { Style::Ghost },
                    true,
                )
                .aria_selected(active),
            );
        }
        main = main.child(groups).child(
            row()
                .flex_wrap()
                .child(div().flex_1().min_w(px(172.)).child(state.query.clone()))
                .child(
                    self.community_button(
                        cx,
                        "community-offline-only",
                        "Downloaded only",
                        Action::ToggleDownloaded,
                        if state.downloaded_only {
                            Style::Active
                        } else {
                            Style::Normal
                        },
                        !loading,
                    )
                    .aria_selected(state.downloaded_only),
                )
                .child(self.community_button(
                    cx,
                    "community-save-offline",
                    "Save Offline…",
                    Action::SaveOffline,
                    Style::Normal,
                    online && state.group.is_some() && !loading,
                )),
        );
        if let Some(error) = &state.error {
            return main
                .child(self.hint(error).text_color(rgb(t.warning)))
                .child(self.community_button(
                    cx,
                    "community-load-retry",
                    "Try again",
                    Action::ReloadLocal,
                    Style::Ghost,
                    true,
                ));
        }
        if loading && page.items.is_empty() {
            return main.child(self.hint("Checking local previews…"));
        }
        if page.items.is_empty() {
            return main
                .child(label(if state.downloaded_only {
                    "No downloaded icons match"
                } else {
                    "No community icons match"
                }))
                .child(self.hint(if state.downloaded_only {
                    "Choose an icon while online or save a category for offline use."
                } else {
                    "Try another name or switch categories."
                }))
                .child(self.community_button(
                    cx,
                    "community-clear",
                    "Clear search",
                    Action::ClearSearch,
                    Style::Ghost,
                    true,
                ));
        }

        let next = page.offset.saturating_add(state.grid.capacity);
        main = main.child(
            row()
                .justify_between()
                .flex_wrap()
                .child(self.hint(format!(
                    "{}–{} of {} reviewed icons",
                    page.offset + 1,
                    page.offset + page.items.len(),
                    page.total
                )))
                .when(page.offset > 0 || next < page.total, |e| {
                    e.child(
                        row()
                            .child(self.community_button(
                                cx,
                                "community-page-prev",
                                "Previous",
                                Action::Page(page.offset.saturating_sub(state.grid.capacity)),
                                Style::Ghost,
                                page.offset > 0,
                            ))
                            .child(self.community_button(
                                cx,
                                "community-page-next",
                                "Next",
                                Action::Page(next),
                                Style::Ghost,
                                next < page.total,
                            )),
                    )
                }),
        );
        let tiles = div()
            .grid()
            .grid_cols(state.grid.columns)
            .gap(px(layout::COMMUNITY_GAP))
            .w_full()
            .children(page.items.iter().map(|item| {
                let selected = Some(item.id) == state.selected;
                let action = Action::Select(item.id);
                let cached = state.images.get(item.id).cloned();
                let ready = cached.is_some();
                let status = state.thumbnail_status(item.id);
                let name = format!(
                    "{} · {} · Sameera and contributors · {status}",
                    item.name,
                    item.group.title()
                );
                let preview = self
                    .action(
                        cx,
                        format!("community-item-{}", item.id),
                        format!("Select {name}"),
                        Cmd::Community(action),
                        !loading,
                    )
                    .when(self.busy.is_none() && !loading, |el| {
                        el.on_key_down(cx.listener(move |this, event, w, cx| {
                            if activated(event) {
                                this.command(Cmd::Community(action), w, cx);
                                cx.stop_propagation();
                            }
                        }))
                    })
                    .tooltip(super::symbols_grid::caption(name, t))
                    .aria_selected(selected)
                    .w_full()
                    .min_h_0()
                    .min_w_0()
                    .flex_1()
                    .p(px(3.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .size(px(60.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(cached, |el, p| el.child(img(p).size(px(60.))))
                            .when(!ready, |el| el.child(glyph(Glyph::Folder, t.dim, 29.))),
                    )
                    .child(
                        label(item.name)
                            .text_size(px(13.))
                            .line_height(px(15.))
                            .text_center()
                            .line_clamp(2),
                    );
                let details = item
                    .cache_note
                    .as_deref()
                    .or_else(|| (!ready).then_some(status));
                let mut card = column()
                    .w_full()
                    .min_w_0()
                    .h(px(layout::COMMUNITY_TILE_HEIGHT))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if selected {
                        gpui::Hsla::from(rgb(t.accent))
                    } else {
                        gpui::transparent_black()
                    })
                    .bg(rgb(if selected { t.tint } else { t.surface }))
                    .items_center()
                    .gap(px(0.))
                    .pb(px(4.))
                    .child(preview);
                if selected {
                    // Sibling buttons, not clickable children of a button. Tab,
                    // screen readers, and direct Apply all retain their own targets.
                    let quick =
                        |suffix: &'static str, title: &'static str, icon, action, enabled| {
                            let enabled = enabled && self.busy.is_none() && !loading;
                            self.action(
                                cx,
                                format!("community-{suffix}-{}", item.id),
                                format!("{title}: {}", item.name),
                                Cmd::Community(action),
                                enabled,
                            )
                            .size(px(30.))
                            .flex()
                            .justify_center()
                            .items_center()
                            .tooltip(super::symbols_grid::caption(title.into(), t))
                            .when(enabled, |el| {
                                el.on_key_down(cx.listener(move |this, event, w, cx| {
                                    if activated(event) {
                                        this.command(Cmd::Community(action), w, cx);
                                        cx.stop_propagation();
                                    }
                                }))
                            })
                            .child(glyph(icon, t.ink, 16.))
                        };
                    card = card.child(
                        row()
                            .gap(px(6.))
                            .h(px(30.))
                            .justify_center()
                            .child(if ready {
                                quick(
                                    "save",
                                    "Save to My Icons",
                                    Glyph::Save,
                                    Action::SaveToLibrary,
                                    true,
                                )
                            } else {
                                quick(
                                    "retry",
                                    "Retry preview",
                                    Glyph::Redo,
                                    Action::RetrySelected,
                                    online,
                                )
                            })
                            .child(quick(
                                "original",
                                "View original",
                                Glyph::External,
                                Action::ArtworkSource,
                                true,
                            )),
                    );
                } else if let Some(details) = details {
                    card = card.child(
                        self.hint(details)
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .px(px(3.))
                            .w_full()
                            .text_center()
                            .truncate(),
                    );
                }
                card
            }));
        main.child(self.observe_community_tiles(tiles, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_labels_round_up_small_assets() {
        assert_eq!(bytes_label(1025), "2 KB");
        assert_eq!(bytes_label(2_097_152), "2.0 MB");
    }
}
