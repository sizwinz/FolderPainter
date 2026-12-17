use super::*;
use crate::community_gallery::{Action, Review};
use folderpainter_lib::native_bridge::community_gallery as source;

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
            Review::Enable => (
                "Enable Sameera’s reviewed source?",
                "FolderPainter can download icons from raw.githubusercontent.com. No account is needed. Search text stays on this device, and nothing downloads until you request it.".into(),
                "Enable this source",
            ),
            Review::Unlock => (
                "Turn off Offline Lock?",
                "This changes the profile-wide setting. It doesn’t enable any source or start a download. You can turn Offline Lock back on here.".into(),
                "Turn off Offline Lock",
            ),
            Review::Show => (
                "Show online provider collections?",
                "This changes the profile-wide visibility setting. Your per-source download consent stays separate.".into(),
                "Show collections",
            ),
            Review::SaveOffline(group, icons, bytes) => (
                "Save this collection offline?",
                format!("{icons} reviewed icons from {} · up to {}. Already downloaded icons are kept. Nothing is added to My Icons or applied to a folder.",
                    group.title(), bytes_label(bytes)),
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
                        Action::Confirm,
                        Style::Primary,
                        true,
                    ))
                    .child(self.community_button(
                        cx,
                        "community-cancel",
                        "Cancel",
                        Action::Dismiss,
                        Style::Normal,
                        true,
                    )),
            )
    }

    pub(super) fn community_view(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let state = &self.community;
        let mut main = column().gap(px(13.)).flex_none().p(px(20.))
            .child(column().gap(px(4.))
                .child(heading("Community Gallery"))
                .child(self.hint("Folder icons from approved community sources, separate from Offline Icons and Starter Packs.")));
        #[cfg(feature = "personal-community-testing")]
        {
            main = main.child(self.personal_community_view(cx));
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
        let online = page.access.can_fetch();
        let loading = state.load.is_some();
        let status = if page.access.offline_lock {
            "Offline Lock is on"
        } else if page.access.hidden {
            "Online collections are hidden"
        } else if !page.access.opted_in {
            "Downloads are off for this source"
        } else {
            "GitHub downloads enabled"
        };
        let mut access = row().flex_wrap().gap(px(6.));
        if page.access.offline_lock {
            access = access.child(self.community_button(
                cx,
                "community-unlock",
                "Turn off Offline Lock…",
                Action::ReviewUnlock,
                Style::Normal,
                true,
            ));
        } else {
            if page.access.hidden {
                access = access.child(self.community_button(
                    cx,
                    "community-show",
                    "Show online collections…",
                    Action::ReviewShow,
                    Style::Normal,
                    true,
                ));
            }
            access = access.child(self.community_button(
                cx,
                "community-lock",
                "Turn on Offline Lock",
                Action::Lock,
                Style::Ghost,
                true,
            ));
        }
        if page.access.opted_in {
            access = access.child(self.community_button(
                cx,
                "community-off",
                "Disable this source",
                Action::Disable,
                Style::Ghost,
                true,
            ));
        } else {
            access = access.child(self.community_button(
                cx,
                "community-on",
                "Enable this source…",
                Action::ReviewEnable,
                if page.access.offline_lock {
                    Style::Normal
                } else {
                    Style::Primary
                },
                true,
            ));
        }
        main = main.child(column().gap(px(7.)).px(px(13.)).py(px(11.)).rounded(px(12.)).bg(rgb(t.surface))
            .child(row().justify_between().flex_wrap()
                .child(label("Sameera’s Folder Icons"))
                .child(self.hint(status).text_color(rgb(if online { t.accent } else { t.dim }))))
            .child(self.hint(format!("{} reviewed icons from {} upstream candidates · Sameera and contributors",
                page.reviewed_total, source::SAMEERA_UPSTREAM_COUNT)))
            .child(self.hint("CC0-1.0 applies to the upstream publisher’s rights. Branded and unreviewed art is not included."))
            .child(
                column().gap(px(2.)).children(
                    source::HELD_SOURCES.into_iter().map(|(title, reason)| self.hint(format!("{title} not available: {reason}")))
                )
            )
            .child(access)
            .child(row().flex_wrap()
                .child(self.community_button(cx, "community-source", "GitHub source", Action::Source, Style::Ghost, true))
                .child(self.community_button(cx, "community-license", "CC0 notice", Action::License, Style::Ghost, true))));
        if let Some(review) = state.review {
            main = main.child(self.community_review(cx, review));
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
                    "community-refresh",
                    if online && !state.downloaded_only {
                        "Refresh previews"
                    } else {
                        "Refresh local list"
                    },
                    if online && !state.downloaded_only {
                        Action::RefreshPreviews
                    } else {
                        Action::ReloadLocal
                    },
                    Style::Normal,
                    !loading,
                ))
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
        if loading {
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
                    "Download a preview or save a category offline first."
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

        let next = page.offset.saturating_add(source::PAGE_SIZE);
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
                                Action::Page(page.offset.saturating_sub(source::PAGE_SIZE)),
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
        if let Some(item) = state.selection() {
            let cached = state.images.contains_key(item.id);
            main = main.child(
                column()
                    .gap(px(5.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(11.))
                    .bg(rgb(t.surface))
                    .child(
                        row()
                            .flex_wrap()
                            .justify_between()
                            .child(label(item.name))
                            .child(self.hint(if cached {
                                "Available offline".into()
                            } else {
                                format!("{} from GitHub", bytes_label(item.download_bytes))
                            })),
                    )
                    .child(self.hint(format!("{} · Sameera and contributors", item.group.title())))
                    .when_some(item.cache_note.as_deref(), |el, note| {
                        el.child(self.hint(note).text_color(rgb(t.warning)))
                    })
                    .child(
                        row()
                            .flex_wrap()
                            .when(cached, |el| {
                                el.child(self.community_button(
                                    cx,
                                    "community-save-icon",
                                    "Save to My Icons",
                                    Action::SaveToLibrary,
                                    Style::Primary,
                                    true,
                                ))
                            })
                            .when(!cached, |el| {
                                el.child(self.community_button(
                                    cx,
                                    "community-download-icon",
                                    "Download preview",
                                    Action::DownloadSelected,
                                    Style::Primary,
                                    online,
                                ))
                            })
                            .child(self.community_button(
                                cx,
                                "community-art-source",
                                "View original",
                                Action::ArtworkSource,
                                Style::Ghost,
                                true,
                            )),
                    ),
            );
        }
        main.child(
            row()
                .gap(px(8.))
                .flex_wrap()
                .children(page.items.iter().map(|item| {
                    let selected = Some(item.id) == state.selected;
                    let action = Action::Select(item.id);
                    let cached = state.images.get(item.id).cloned();
                    let ready = cached.is_some();
                    self.action(
                        cx,
                        format!("community-item-{}", item.id),
                        format!("Select {}", item.name),
                        Cmd::Community(action),
                        true,
                    )
                    .when(self.busy.is_none(), |el| {
                        el.on_key_down(cx.listener(move |this, event, w, cx| {
                            if activated(event) {
                                this.command(Cmd::Community(action), w, cx);
                                cx.stop_propagation();
                            }
                        }))
                    })
                    .aria_selected(selected)
                    .flex_none()
                    .w(px(119.))
                    .h(px(140.))
                    .p(px(7.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .bg(rgb(if selected { t.tint } else { t.surface }))
                    .when(selected, |el| el.border_color(rgb(t.accent)))
                    .child(
                        div()
                            .size(px(67.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(cached, |el, picture| el.child(img(picture).size(px(67.))))
                            .when(!ready, |el| el.child(glyph(Glyph::Folder, t.dim, 31.))),
                    )
                    .child(
                        label(item.name)
                            .text_size(px(13.))
                            .line_height(px(16.))
                            .text_center()
                            .line_clamp(2),
                    )
                    .child(
                        self.hint(if ready { "Offline" } else { "Not downloaded" })
                            .text_size(px(10.))
                            .line_height(px(13.)),
                    )
                })),
        )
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
