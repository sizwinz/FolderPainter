use super::*;
use crate::community_gallery::{Action, Review};
use folderpainter_core::native_bridge::community_gallery as source;

fn activated(event: &KeyDownEvent) -> bool {
    !event.is_held
        && !event.keystroke.modifiers.modified()
        && matches!(event.keystroke.key.as_str(), "enter" | "space")
}

pub(super) fn bytes_label(bytes: u64) -> String {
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
                    "{icons} reviewed icons from {} · up to {}. Already downloaded icons are kept.",
                    group.title(),
                    bytes_label(bytes)
                ),
                "Download collection",
            ),
        };
        let t = self.theme;
        let sync_enabled = self.settings.add_downloads_to_library;
        column()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(11.))
            .bg(rgb(t.tint))
            .child(label(title))
            .child(self.hint(explanation))
            .when(matches!(review, Review::SaveOffline(..)), |el| {
                el.child(
                    self.action(
                        cx,
                        "community-sync-library",
                        self.tr("Also add downloaded icons to My Icons"),
                        Cmd::ToggleAddDownloadsToLibrary,
                        self.busy.is_none(),
                    )
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .border_0()
                    .px(px(4.))
                    .py(px(2.))
                    .role(Role::CheckBox)
                    .aria_toggled(sync_enabled.into())
                    .child(
                        div()
                            .size(px(16.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(rgb(if sync_enabled { t.primary } else { t.hover }))
                            .when(sync_enabled, |b| {
                                b.bg(rgb(t.primary))
                                    .child(glyph(Glyph::Check, t.primary_text, 13.))
                            }),
                    )
                    .child(self.hint(self.tr("Also add downloaded icons to My Icons"))),
                )
            })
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
        let short =
            crate::layout::compact(self.viewport.0, self.viewport.1) && self.viewport.1 < 600.;
        let mut header = column().flex_none().gap(px(12.)).child(
            row()
                .justify_between()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    column()
                        .gap(px(4.))
                        .child(heading("Community icons"))
                        .child(self.hint(if self.viewing_sameera() {
                        "Select an icon to apply it. Save or view the original from its tile."
                    } else {
                        "Select one icon, then apply it directly. Saving to My Icons is optional."
                    })),
                )
                .child(self.thumb_size_selector(cx, "community-thumb")),
        );
        #[cfg(feature = "personal-community-testing")]
        {
            header = header.child(self.community_sources(cx));
            if !self.viewing_sameera() {
                return column()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .p(px(20.))
                    .gap(px(12.))
                    .child(header)
                    .child(self.personal_community_view(cx));
            }
        }
        let main_scroll = |content: Div| {
            column()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .p(px(20.))
                .gap(px(12.))
                .child(grid_scrollbar::viewport(
                    content
                        .id("community-non-grid")
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.ui_scrolls.community_non_grid),
                    self.ui_scrolls.community_non_grid.clone(),
                    "community-non-grid-scrollbar",
                    t,
                ))
        };
        let Some(page) = state.page.as_ref() else {
            return main_scroll(
                header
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
                    }),
            );
        };
        let online = !page.access.hidden && !self.settings.disable_all_online_providers;
        let loading = state.load.is_some();
        if self.settings.disable_all_online_providers {
            header = header.child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.edge))
                    .child(
                        self.hint(self.tr(
                            "Offline mode is on. Cached icons still work; turn it off to load new previews.",
                        ))
                        .text_size(px(12.5))
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(
                        self.button(
                            cx,
                            "community-disable-offline",
                            self.tr("Turn off Offline mode"),
                            Cmd::ToggleOfflineLock,
                            Style::Normal,
                            self.busy.is_none(),
                        )
                        .h(px(30.)),
                    ),
            );
        }
        header = header.child(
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
            header = header.child(self.community_review(cx, review));
            if matches!(review, Review::LearnMore) {
                header = header.child(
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
        header = header.child(groups).child(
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
                ))
                .child(
                    self.button(
                        cx,
                        "community-open-pngs",
                        match state.offline_stats.as_ref() {
                            Some(s) if s.files > 0 => {
                                format!("PNGs · {}", bytes_label(s.bytes))
                            }
                            _ => "PNGs".to_owned(),
                        },
                        Cmd::OpenOfflineFolder,
                        Style::Ghost,
                        true,
                    )
                    .tooltip(super::symbols_grid::caption(
                        "Open category-organized offline PNG folder".into(),
                        t,
                    )),
                ),
        );
        if let Some(error) = &state.error {
            return main_scroll(
                header
                    .child(self.hint(error).text_color(rgb(t.warning)))
                    .child(self.community_button(
                        cx,
                        "community-load-retry",
                        "Try again",
                        Action::ReloadLocal,
                        Style::Ghost,
                        true,
                    )),
            );
        }
        if loading && page.items.is_empty() {
            return main_scroll(header.child(self.hint("Checking local previews…")));
        }
        if page.items.is_empty() {
            return main_scroll(
                header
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
                    )),
            );
        }

        let count_text = if page.items.len() < page.total {
            format!("{} of {} reviewed icons", page.items.len(), page.total)
        } else {
            format!("{} reviewed icons", page.total)
        };
        header = header.child(self.hint(count_text));

        let total = page.items.len();
        let columns = usize::from(state.grid.columns).max(1);
        let thumb = self.thumb_size();
        let row_pitch = thumb.community_row_pitch();
        let render_range = if state.window.is_empty() {
            0..(columns * 4).min(total)
        } else {
            state.window.start.min(total)..state.window.end.min(total)
        };
        let start_row = render_range.start / columns;
        let ids: Vec<&'static str> = page.items.iter().map(|a| a.id).collect();
        let revision = self.community_revision();
        let allow_fetch = !state.downloaded_only && online;

        let tiles = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(start_row as f32 * row_pitch))
            .grid()
            .grid_cols(state.grid.columns)
            .gap(px(layout::COMMUNITY_GAP))
            .w_full()
            .children(page.items[render_range].iter().map(|item| {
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
                let ctx_id = item.id;
                let preview = self
                    .action(
                        cx,
                        format!("community-item-{}", item.id),
                        format!("Select {name}"),
                        Cmd::Community(action),
                        !loading,
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                            this.command(
                                Cmd::OpenContextMenu(
                                    e.position,
                                    ContextMenu::Sameera {
                                        id: ctx_id,
                                        ready,
                                        online,
                                    },
                                ),
                                w,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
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
                            .size(px(self.thumb_size().community_icon_size()))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(cached, |el, p| {
                                el.child(img(p).size(px(self.thumb_size().community_icon_size())))
                            })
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
                    .h(px(self.thumb_size().community_tile_height()))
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
                    let compact_actions = self.thumb_size() == saved_grid::ThumbSize::Small;
                    let btn_size = if compact_actions { 26. } else { 28. };
                    let glyph_size = if compact_actions { 14. } else { 15. };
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
                            .size(px(btn_size))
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
                            .child(glyph(icon, t.ink, glyph_size))
                        };
                    card = card.child(
                        row()
                            .gap(px(if compact_actions { 3. } else { 4. }))
                            .h(px(30.))
                            .justify_center()
                            .child(if ready {
                                quick(
                                    "save",
                                    self.tr("Save to My Icons"),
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
                                "png",
                                "Save PNG offline",
                                Glyph::Download,
                                Action::SavePng,
                                ready || online,
                            ))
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
        let view = cx.weak_entity();
        let scroll = state.scroll.clone();
        let spacer_h = (total.div_ceil(columns) as f32 * row_pitch - layout::COMMUNITY_GAP).max(0.);
        let spacer = div().relative().w_full().h(px(spacer_h)).child(tiles);
        let measured_grid = div()
            .flex_none()
            .w_full()
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(grid) = bounds.first() else {
                    return;
                };
                let clip = window.content_mask().bounds;
                let (vis, ahead) = crate::community_gallery::virtual_window(
                    f32::from(clip.top() - grid.top()),
                    f32::from(clip.size.height),
                    row_pitch,
                    columns,
                    total,
                    allow_fetch,
                );
                let next_render = vis.start..ahead.end.max(vis.end);
                let vis_ids: Vec<_> = if allow_fetch {
                    ids[vis].to_vec()
                } else {
                    Vec::new()
                };
                let ahead_ids: Vec<_> = if allow_fetch {
                    ids[ahead].to_vec()
                } else {
                    Vec::new()
                };
                if !view
                    .read_with(cx, |this, _| {
                        this.community_window_changed(
                            revision,
                            &next_render,
                            &vis_ids,
                            &ahead_ids,
                            allow_fetch,
                        )
                    })
                    .unwrap_or(false)
                {
                    return;
                }
                let view = view.clone();
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| {
                        this.update_community_window(
                            revision,
                            next_render,
                            vis_ids,
                            ahead_ids,
                            allow_fetch,
                            cx,
                        );
                    })
                    .ok();
                });
            })
            .child(spacer);
        let rows = total.div_ceil(columns);
        let key_scroll = scroll.clone();
        let grid = div()
            .id("community-icon-grid")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .role(Role::List)
            .focusable()
            .tab_index(0)
            .aria_label("Community icons")
            .on_key_down(cx.listener(move |_, event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let Some(target_row) = saved_grid::key_target_stride(
                    event.keystroke.key.as_str(),
                    -f32::from(key_scroll.offset().y),
                    f32::from(key_scroll.bounds().size.height),
                    rows,
                    row_pitch,
                ) else {
                    return;
                };
                let limit = f32::from(key_scroll.max_offset().y).max(0.);
                let y = (target_row as f32 * row_pitch).clamp(0., limit);
                key_scroll.set_offset(point(key_scroll.offset().x, px(-y)));
                window.refresh();
                cx.stop_propagation();
            }))
            .child(measured_grid);
        column()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .p(px(20.))
            .gap(px(12.))
            .child(grid_scrollbar::capped_viewport(
                header
                    .id("community-controls")
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.ui_scrolls.community_controls),
                self.ui_scrolls.community_controls.clone(),
                "community-controls-scrollbar",
                gpui::relative(if short { 0.45 } else { 0.56 }).into(),
                t,
            ))
            .child(self.divider())
            .child(grid_scrollbar::viewport(
                grid,
                state.scroll.clone(),
                "community-icons-scrollbar",
                t,
            ))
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
