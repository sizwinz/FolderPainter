//! Settings view panel for customizing Windows Explorer right-click menu entries.
use super::*;
use crate::menu_editor::Action;
use folderpainter_core::cli::preset_id_from_name;

impl Studio {
    pub(super) fn menu_editor_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let ed = &self.menu_editor;
        let Some(cfg) = &ed.draft else {
            return column();
        };
        let available = self.busy.is_none() && self.modal.is_none();
        let menu_btn =
            |id: ElementId, text: String, action: Action, style: Style, enabled: bool| {
                self.button(
                    cx,
                    id,
                    text,
                    Cmd::MenuEditor(action),
                    style,
                    available && enabled,
                )
            };
        let mini_switch = |id: &'static str, text: &'static str, action: Action, value: bool| {
            self.action(cx, id, text, Cmd::MenuEditor(action), available)
                .flex()
                .justify_between()
                .items_center()
                .px(px(6.))
                .h(px(34.))
                .role(Role::Switch)
                .aria_toggled(value.into())
                .child(div().text_size(px(13.)).child(text))
                .child(
                    row()
                        .w(px(36.))
                        .h(px(20.))
                        .px(px(2.))
                        .rounded_full()
                        .when(value, |e| e.justify_end())
                        .bg(rgb(if value { t.primary } else { t.hover }))
                        .child(div().size(px(16.)).rounded_full().bg(rgb(if value {
                            t.primary_text
                        } else {
                            0xffffff
                        }))),
                )
        };
        let stepper = |id_prefix: &'static str,
                       caption: &'static str,
                       kind: &'static str,
                       value: usize,
                       min: usize,
                       max: usize| {
            row()
                .justify_between()
                .flex_wrap()
                .gap(px(6.))
                .child(self.hint(caption).min_w_0())
                .child(
                    row()
                        .flex_none()
                        .gap(px(6.))
                        .child(
                            menu_btn(
                                format!("{id_prefix}-dec").into(),
                                "-".into(),
                                Action::StepLimit(kind, -1),
                                Style::Normal,
                                value > min,
                            )
                            .w(px(28.))
                            .h(px(28.))
                            .px(px(0.)),
                        )
                        .child(
                            div()
                                .min_w(px(26.))
                                .text_center()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(value.to_string()),
                        )
                        .child(
                            menu_btn(
                                format!("{id_prefix}-inc").into(),
                                "+".into(),
                                Action::StepLimit(kind, 1),
                                Style::Normal,
                                value < max,
                            )
                            .w(px(28.))
                            .h(px(28.))
                            .px(px(0.)),
                        ),
                )
        };

        let mut sections = column().gap(px(8.));
        let section_count = cfg.section_order.len();
        for (idx, sec) in cfg.section_order.iter().enumerate() {
            let mut card = column()
                .p(px(10.))
                .gap(px(8.))
                .rounded(px(10.))
                .bg(rgb(t.surface))
                .border_1()
                .border_color(rgb(t.edge))
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(
                            self.action(
                                cx,
                                ("menu-sec-toggle", idx),
                                format!("Toggle {}", sec.label),
                                Cmd::MenuEditor(Action::ToggleSection(idx)),
                                available,
                            )
                            .flex()
                            .flex_1()
                            .min_w(px(140.))
                            .items_center()
                            .gap(px(8.))
                            .px(px(4.))
                            .py(px(2.))
                            .role(Role::Switch)
                            .aria_toggled(sec.enabled.into())
                            .child(
                                row()
                                    .flex_none()
                                    .w(px(34.))
                                    .h(px(20.))
                                    .px(px(2.))
                                    .rounded_full()
                                    .when(sec.enabled, |e| e.justify_end())
                                    .bg(rgb(if sec.enabled { t.primary } else { t.hover }))
                                    .child(div().size(px(16.)).rounded_full().bg(rgb(
                                        if sec.enabled {
                                            t.primary_text
                                        } else {
                                            0xffffff
                                        },
                                    ))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(sec.label.clone()),
                            ),
                        )
                        .child(
                            row()
                                .flex_none()
                                .gap(px(4.))
                                .child(
                                    menu_btn(
                                        ("menu-sec-up", idx).into(),
                                        "Up".into(),
                                        Action::MoveSection(idx, true),
                                        Style::Ghost,
                                        idx > 0,
                                    )
                                    .h(px(26.))
                                    .px(px(7.)),
                                )
                                .child(
                                    menu_btn(
                                        ("menu-sec-down", idx).into(),
                                        "Down".into(),
                                        Action::MoveSection(idx, false),
                                        Style::Ghost,
                                        idx + 1 < section_count,
                                    )
                                    .h(px(26.))
                                    .px(px(7.)),
                                ),
                        ),
                );
            match sec.id.as_str() {
                "pinned" if sec.enabled => {
                    card = card.child(stepper(
                        "menu-pin-limit",
                        "Maximum pinned icons",
                        "pinned",
                        cfg.max_pinned_icons,
                        1,
                        24,
                    ));
                    if ed.pinned_ids.is_empty() {
                        card = card.child(
                            self.hint("No icons pinned yet. Pin icons from the list below."),
                        );
                    } else {
                        let pin_count = ed.pinned_ids.len();
                        for (p_idx, id) in ed.pinned_ids.iter().enumerate() {
                            let icon = ed.icons.iter().find(|i| &i.id == id);
                            let base_name = icon
                                .map(|i| i.display_name.as_str())
                                .unwrap_or("Missing icon");
                            let custom_name = cfg
                                .custom_pin_titles
                                .get(id)
                                .map(|s| s.as_str())
                                .filter(|s| !s.is_empty())
                                .unwrap_or(base_name);
                            let is_renaming = ed
                                .editing_pin
                                .as_ref()
                                .is_some_and(|(editing, _)| editing == id);
                            let pin_row = if is_renaming {
                                let (_, field) = ed.editing_pin.as_ref().unwrap();
                                row()
                                    .gap(px(6.))
                                    .child(div().flex_1().min_w_0().child(field.clone()))
                                    .child(
                                        menu_btn(
                                            ("menu-pin-save-name", p_idx).into(),
                                            "Done".into(),
                                            Action::CommitRenamePin,
                                            Style::Primary,
                                            true,
                                        )
                                        .h(px(30.)),
                                    )
                                    .child(
                                        menu_btn(
                                            ("menu-pin-cancel-name", p_idx).into(),
                                            "Cancel".into(),
                                            Action::CancelRenamePin,
                                            Style::Ghost,
                                            true,
                                        )
                                        .h(px(30.)),
                                    )
                            } else {
                                row()
                                    .justify_between()
                                    .flex_wrap()
                                    .gap(px(6.))
                                    .px(px(8.))
                                    .py(px(4.))
                                    .rounded(px(8.))
                                    .bg(rgb(t.panel))
                                    .child(
                                        row()
                                            .flex_1()
                                            .min_w(px(140.))
                                            .gap(px(8.))
                                            .when_some(
                                                icon.and_then(|i| {
                                                    i.preview_data_url.as_deref().and_then(from_url)
                                                }),
                                                |el, pic| {
                                                    el.child(img(pic).size(px(22.)).flex_none())
                                                },
                                            )
                                            .child(
                                                row()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap(px(6.))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.))
                                                            .truncate()
                                                            .child(custom_name.to_owned()),
                                                    )
                                                    .when(
                                                        icon.is_none_or(|i| !i.file_exists),
                                                        |el| {
                                                            el.child(
                                                                self.hint("Missing file")
                                                                    .text_size(px(11.))
                                                                    .text_color(rgb(t.warning))
                                                                    .flex_none(),
                                                            )
                                                        },
                                                    ),
                                            ),
                                    )
                                    .child(
                                        row()
                                            .flex_none()
                                            .flex_wrap()
                                            .gap(px(4.))
                                            .child(
                                                menu_btn(
                                                    ("menu-pin-up", p_idx).into(),
                                                    "Up".into(),
                                                    Action::MovePin(p_idx, true),
                                                    Style::Ghost,
                                                    p_idx > 0,
                                                )
                                                .h(px(26.))
                                                .px(px(6.)),
                                            )
                                            .child(
                                                menu_btn(
                                                    ("menu-pin-down", p_idx).into(),
                                                    "Down".into(),
                                                    Action::MovePin(p_idx, false),
                                                    Style::Ghost,
                                                    p_idx + 1 < pin_count,
                                                )
                                                .h(px(26.))
                                                .px(px(6.)),
                                            )
                                            .child(
                                                menu_btn(
                                                    ("menu-pin-rename", p_idx).into(),
                                                    "Label".into(),
                                                    Action::BeginRenamePin(id.clone()),
                                                    Style::Ghost,
                                                    true,
                                                )
                                                .h(px(26.))
                                                .px(px(6.)),
                                            )
                                            .child(
                                                menu_btn(
                                                    ("menu-pin-remove", p_idx).into(),
                                                    "Unpin".into(),
                                                    Action::UnpinIcon(id.clone()),
                                                    Style::Normal,
                                                    true,
                                                )
                                                .h(px(26.))
                                                .px(px(7.)),
                                            ),
                                    )
                            };
                            card = card.child(pin_row);
                        }
                    }
                    let pin_filter = ed
                        .pin_query
                        .as_ref()
                        .map(|q| q.read(cx).value().trim().to_lowercase())
                        .unwrap_or_default();
                    let unpinned: Vec<&LibraryIconView> = ed
                        .icons
                        .iter()
                        .filter(|icon| {
                            icon.file_exists
                                && !ed.pinned_ids.contains(&icon.id)
                                && (pin_filter.is_empty()
                                    || icon.display_name.to_lowercase().contains(&pin_filter))
                        })
                        .collect();
                    let total_unpinned = ed
                        .icons
                        .iter()
                        .filter(|icon| icon.file_exists && !ed.pinned_ids.contains(&icon.id))
                        .count();
                    if total_unpinned > 0 {
                        let mut tiles = row().flex_wrap().gap(px(6.));
                        for (u_idx, icon) in unpinned.iter().enumerate() {
                            let label = format!("Pin {}", icon.display_name);
                            let pic = icon.preview_data_url.as_deref().and_then(from_url);
                            tiles = tiles.child(
                                self.action(
                                    cx,
                                    ("menu-pin-add", u_idx),
                                    label.clone(),
                                    Cmd::MenuEditor(Action::PinIcon(icon.id.clone())),
                                    available,
                                )
                                .tooltip(super::symbols_grid::caption(label, t))
                                .size(px(44.))
                                .flex_none()
                                .rounded(px(10.))
                                .relative()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgb(t.panel))
                                .border_color(rgb(t.edge))
                                .child(if let Some(pic) = pic {
                                    img(pic).size(px(32.)).flex_none().into_any_element()
                                } else {
                                    glyph(Glyph::Photo, t.dim, 22.).into_any_element()
                                })
                                .child(
                                    div()
                                        .absolute()
                                        .right(px(2.))
                                        .bottom(px(2.))
                                        .size(px(15.))
                                        .rounded_full()
                                        .bg(rgb(t.surface))
                                        .border_1()
                                        .border_color(rgb(t.edge))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(glyph(Glyph::Add, t.ink, 9.)),
                                ),
                            );
                        }
                        card = card
                            .child(self.hint(format!("Add from My Icons ({total_unpinned}):")))
                            .when_some(ed.pin_query.as_ref(), |el, query| el.child(query.clone()))
                            .child(if unpinned.is_empty() {
                                self.hint("No matching icons to pin.")
                                    .text_size(px(12.))
                                    .into_any_element()
                            } else {
                                grid_scrollbar::capped_viewport(
                                    div()
                                        .id("menu-editor-unpinned-scroll")
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_y_scroll()
                                        .track_scroll(&self.ui_scrolls.menu_unpinned)
                                        .child(tiles),
                                    self.ui_scrolls.menu_unpinned.clone(),
                                    "menu-editor-unpinned-scrollbar",
                                    px(164.).into(),
                                    t,
                                )
                                .into_any_element()
                            });
                    }
                }
                "presets" if sec.enabled => {
                    let mut tiles = row().flex_wrap().gap(px(6.));
                    for (p_idx, preset) in self.presets.iter().enumerate() {
                        let pid = preset_id_from_name(&preset.name);
                        let (on, aria, tip) =
                            preset_tile_info(&cfg.enabled_presets, &pid, &preset.name, &preset.hex);
                        let preview = if let Some(pic) = self.swatches.get(p_idx) {
                            img(pic.clone()).size(px(33.)).into_any_element()
                        } else {
                            div()
                                .size(px(22.))
                                .rounded_full()
                                .bg(hsla(
                                    preset.hue / 360.,
                                    preset.saturation,
                                    preset.lightness,
                                    1.,
                                ))
                                .into_any_element()
                        };
                        tiles = tiles.child(
                            self.action(
                                cx,
                                ("menu-preset", p_idx),
                                aria,
                                Cmd::MenuEditor(Action::TogglePreset(pid)),
                                available,
                            )
                            .tooltip(super::symbols_grid::caption(tip, t))
                            .size(px(44.))
                            .flex_none()
                            .rounded(px(10.))
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(if on { t.tint } else { t.panel }))
                            .border_color(rgb(if on { t.accent } else { t.edge }))
                            .aria_selected(on)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(!on, |el| el.opacity(0.35))
                                    .child(preview),
                            )
                            .when(on, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .right(px(2.))
                                        .bottom(px(2.))
                                        .size(px(15.))
                                        .rounded_full()
                                        .bg(rgb(t.primary))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(glyph(Glyph::Check, t.primary_text, 10.)),
                                )
                            }),
                        );
                    }
                    card = card
                        .child(tiles)
                        .when(!cfg.enabled_presets.is_empty(), |el| {
                            el.child(
                                row().child(
                                    menu_btn(
                                        "menu-presets-all".into(),
                                        "Reset to all presets".into(),
                                        Action::AllPresets,
                                        Style::Ghost,
                                        true,
                                    )
                                    .h(px(26.)),
                                ),
                            )
                        });
                }
                "favorites" if sec.enabled || cfg.sync_favorites_to_menu => {
                    card = card
                        .child(stepper(
                            "menu-fav-limit",
                            "Maximum favorite icons",
                            "favorites",
                            cfg.max_favorite_icons,
                            1,
                            16,
                        ))
                        .child(mini_switch(
                            "menu-sync-favorites",
                            "Always sync favorites to menu",
                            Action::ToggleSyncFavorites,
                            cfg.sync_favorites_to_menu,
                        ));
                }
                "recent" if sec.enabled => {
                    card = card.child(stepper(
                        "menu-recent-limit",
                        "Maximum recent icons",
                        "recent",
                        cfg.max_recent_icons,
                        1,
                        16,
                    ));
                }
                "actions" if sec.enabled => {
                    card = card
                        .child(mini_switch(
                            "menu-action-restore",
                            "Restore Default Icon",
                            Action::ToggleFolderItem("restore"),
                            cfg.include_restore_action,
                        ))
                        .child(mini_switch(
                            "menu-action-import",
                            "Import Icon to Library...",
                            Action::ToggleFolderItem("import"),
                            cfg.include_import_action,
                        ))
                        .child(mini_switch(
                            "menu-action-open",
                            "More Icons (Open FolderPainter)...",
                            Action::ToggleFolderItem("open"),
                            cfg.include_open_app_action,
                        ));
                }
                _ => {}
            }
            sections = sections.child(card);
        }

        column()
            .flex_none()
            .w_full()
            .p(px(14.))
            .gap(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(t.accent))
            .bg(rgb(t.panel))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        label("Customize right-click menu")
                            .min_w_0()
                            .whitespace_normal()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        menu_btn(
                            "menu-editor-close".into(),
                            "Close".into(),
                            Action::Close,
                            Style::Ghost,
                            true,
                        )
                        .h(px(28.)),
                    ),
            )
            .when_some(ed.title_input.as_ref(), |el, field| {
                el.child(
                    column()
                        .gap(px(4.))
                        .child(self.hint("Menu title"))
                        .child(field.clone()),
                )
            })
            .child(sections)
            .child(
                row()
                    .justify_end()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(menu_btn(
                        "menu-editor-cancel".into(),
                        "Cancel".into(),
                        Action::Close,
                        Style::Ghost,
                        true,
                    ))
                    .child(menu_btn(
                        "menu-editor-save".into(),
                        "Save & refresh menu".into(),
                        Action::Save,
                        Style::Primary,
                        true,
                    )),
            )
    }
}

fn preset_tile_info(
    enabled_presets: &[String],
    preset_id: &str,
    name: &str,
    hex: &str,
) -> (bool, String, String) {
    let on = enabled_presets.is_empty() || enabled_presets.iter().any(|id| id == preset_id);
    let aria = if on {
        format!("Hide {name} preset")
    } else {
        format!("Show {name} preset")
    };
    let tip = if on {
        format!("{name} · {hex}")
    } else {
        format!("{name} · {hex} · Hidden")
    };
    (on, aria, tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_only_preset_tile_reports_visibility_and_tooltip() {
        let (on, aria, tip) = preset_tile_info(&[], "crimson-red", "Crimson Red", "#DC2626");
        assert!(on);
        assert_eq!(aria, "Hide Crimson Red preset");
        assert_eq!(tip, "Crimson Red · #DC2626");

        let only_amber = vec!["amber-orange".to_owned()];
        let (on, aria, tip) =
            preset_tile_info(&only_amber, "crimson-red", "Crimson Red", "#DC2626");
        assert!(!on);
        assert_eq!(aria, "Show Crimson Red preset");
        assert_eq!(tip, "Crimson Red · #DC2626 · Hidden");
    }
}
