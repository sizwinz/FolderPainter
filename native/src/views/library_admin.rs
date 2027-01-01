use super::*;
use crate::library_admin::{Begin, Form};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SelectionToggle {
    label: &'static str,
    deselect: bool,
    show_select_visible: bool,
}

fn selection_toggle(
    selected: usize,
    total: usize,
    visible_cap: usize,
    cap: usize,
) -> SelectionToggle {
    let max_selectable = total.min(cap);
    let deselect = total > 0 && selected >= max_selectable;
    let label = if deselect {
        "Deselect all"
    } else if total > cap {
        "Select first 250"
    } else {
        "Select all"
    };
    let show_select_visible = !deselect && total > visible_cap && selected < cap;
    SelectionToggle {
        label,
        deselect,
        show_select_visible,
    }
}

// This is the complete normal-mode card toolbar. Commands carry the icon ID,
// never the visible row's index or the previous selection.
fn saved_card_actions(id: &str, favorite: bool) -> [(&'static str, &'static str, Glyph, Cmd); 2] {
    [
        (
            "rename",
            "Rename",
            Glyph::Pencil,
            Cmd::RenameSavedIcon(id.to_owned()),
        ),
        (
            "favorite",
            if favorite { "Unfavorite" } else { "Favorite" },
            if favorite {
                Glyph::StarFilled
            } else {
                Glyph::Star
            },
            Cmd::Favorite(id.to_owned(), !favorite),
        ),
    ]
}

impl Studio {
    /// Two quiet, always-visible targets. The stable IDs survive filtering and
    /// virtual-row reuse, and the tooltip names the action before activation.
    pub(super) fn saved_icon_quick_actions(
        &self,
        cx: &Context<Self>,
        icon: &LibraryIconView,
    ) -> Div {
        let t = self.theme;
        let favorite = icon.is_favorite;
        row()
            .justify_end()
            .gap(px(2.))
            .children(
                saved_card_actions(&icon.id, favorite).map(|(key, verb, glyph_id, cmd)| {
                    let tip = format!("{}: {}", self.tr(verb), icon.display_name);
                    let is_star = matches!(cmd, Cmd::Favorite(..));
                    self.action(
                        cx,
                        format!("saved-{key}-{}", icon.id),
                        tip.clone(),
                        cmd,
                        true,
                    )
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .when(is_star, |el| el.aria_toggled(favorite.into()))
                    // GPUI synthesizes a click on Enter/Space release for a focused
                    // action. No second key handler: a star should toggle exactly once.
                    .tooltip(super::symbols_grid::caption(tip, t))
                    .child(glyph(
                        glyph_id,
                        if is_star && favorite { t.accent } else { t.dim },
                        16.,
                    ))
                }),
            )
    }

    pub(super) fn library_controls(
        &self,
        cx: &Context<Self>,
        _columns: usize,
        _all_ids: Vec<String>,
    ) -> Div {
        let a = &self.library_admin;
        let t = self.theme;
        let lib = &self.library;
        let export_open = self.library_menu == Some(LibraryPopover::Export);
        let menu_bg = if t.dark { 0x161c1b } else { 0xffffff };
        let menu_shadow = gpui::BoxShadow {
            color: hsla(0., 0., 0., if t.dark { 0.54 } else { 0.18 }),
            offset: point(px(0.), px(10.)),
            blur_radius: px(28.),
            spread_radius: px(-2.),
            inset: false,
        };
        let selected_icon = lib
            .icons
            .iter()
            .find(|icon| matches!(&self.choice, Choice::Saved { id, .. } if id == &icon.id));
        let export_ids = pack_hub::selected_export_ids_for_mode(
            a.selecting,
            &a.selected,
            selected_icon.map(|icon| icon.id.as_str()),
        );
        let export_scope = export_ids
            .as_deref()
            .and_then(|ids| pack_hub::export_scope_for_ids(&lib.icons, ids));
        let export_png_enabled = export_ids.as_ref().is_some_and(|ids| {
            ids.iter().any(|id| {
                lib.icons
                    .iter()
                    .find(|icon| &icon.id == id)
                    .is_some_and(pack_hub::is_png_exportable)
            })
        });
        let active_collection = lib
            .collections
            .iter()
            .find(|c| matches!(&lib.filter, Filter::Collection(id) if id == &c.id));
        let pop_item = |id: &'static str, text: String, cmd: Cmd, enabled: bool| {
            let hover_bg = t.soft;
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(text.clone())
                .when(enabled, |d| {
                    d.focusable()
                        .tab_index(0)
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(hover_bg)))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.library_menu = None;
                            this.command(cmd.clone(), w, cx);
                        }))
                })
                .when(!enabled, |d| d.opacity(0.45))
                .w_full()
                .h(px(32.))
                .px(px(10.))
                .rounded(px(7.))
                .flex()
                .items_center()
                .text_size(px(13.))
                .text_color(rgb(t.ink))
                .child(text)
        };
        let export_menu = div()
            .relative()
            .flex_none()
            .child(
                self.button(
                    cx,
                    "library-export-menu",
                    if export_open {
                        "Export ▴"
                    } else {
                        "Export ▾"
                    },
                    Cmd::ToggleLibraryPopover(LibraryPopover::Export),
                    if export_open {
                        Style::Active
                    } else {
                        Style::Normal
                    },
                    true,
                )
                .h(px(32.))
                .aria_selected(export_open),
            )
            .when(export_open, |el| {
                let mut menu = column()
                    .id("library-export-popover")
                    .absolute()
                    .top(px(36.))
                    .right_0()
                    .occlude()
                    .w(px(228.))
                    .p(px(5.))
                    .gap(px(2.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(rgb(t.hover))
                    .bg(rgb(menu_bg))
                    .shadow(vec![menu_shadow]);
                if let (Some(ids), Some(scope)) = (export_ids.clone(), export_scope.clone()) {
                    let count = ids.len();
                    let pack_label = if count > 1 {
                        format!("Export {count} selected (.folderpack)…")
                    } else {
                        "Export selected (.folderpack)…".into()
                    };
                    let png_label = if count > 1 {
                        format!("Export {count} selected (PNG)…")
                    } else {
                        "Export selected (PNG)…".into()
                    };
                    menu = menu
                        .child(pop_item(
                            "export-selected-icon",
                            pack_label,
                            Cmd::ReviewPackExport(scope),
                            true,
                        ))
                        .child(pop_item(
                            "export-selected-png",
                            png_label,
                            Cmd::ExportPngIds(ids),
                            export_png_enabled,
                        ));
                }
                if let Some(c) = active_collection {
                    menu = menu
                        .child(pop_item(
                            "export-collection",
                            "Export collection (.folderpack)…".into(),
                            Cmd::ReviewPackExport(pack_hub::ExportScope::Collection {
                                id: c.id.clone(),
                                name: c.name.clone(),
                            }),
                            c.icon_count > 0,
                        ))
                        .child(pop_item(
                            "export-collection-png",
                            "Export collection (PNGs)…".into(),
                            Cmd::ExportCollectionPng(c.id.clone()),
                            c.icon_count > 0,
                        ));
                }
                menu = menu.child(pop_item(
                    "export-entire-library",
                    "Export entire library…".into(),
                    Cmd::ReviewPackExport(pack_hub::ExportScope::Everything),
                    !lib.icons.is_empty(),
                ));
                el.child(gpui::deferred(menu).with_priority(22))
            });
        row()
            .flex_none()
            .flex_wrap()
            .gap(px(6.))
            .when_some(
                selected_icon.filter(|icon| !a.selecting && icon.design_json.is_some()),
                |el, icon| {
                    el.child(
                        self.button(
                            cx,
                            "edit-selected-design",
                            self.tr(if icon.source_type == "gallery_builtin" {
                                "View artwork"
                            } else {
                                "Edit design"
                            }),
                            Cmd::EditIcon(icon.id.clone()),
                            Style::Normal,
                            icon.file_exists,
                        )
                        .h(px(32.)),
                    )
                },
            )
            .child(
                self.button(
                    cx,
                    "library-organize",
                    if a.selecting {
                        self.tr("Done organizing")
                    } else {
                        self.tr("Organize…")
                    },
                    Cmd::ToggleLibraryOrganize,
                    if a.selecting {
                        Style::Primary
                    } else {
                        Style::Normal
                    },
                    true,
                )
                .h(px(32.))
                .aria_selected(a.selecting),
            )
            .child(export_menu)
    }

    pub(super) fn library_organize_bar(
        &self,
        cx: &Context<Self>,
        columns: usize,
        all_ids: Vec<String>,
    ) -> Div {
        let a = &self.library_admin;
        let t = self.theme;
        let lib = &self.library;
        let n = a.selected.len();
        let collection = match &lib.filter {
            Filter::Collection(id) => lib.collections.iter().position(|c| &c.id == id),
            _ => None,
        };

        let selected_ids: Vec<String> = a.selected.iter().cloned().collect();
        let pack_scope = pack_hub::export_scope_for_ids(&lib.icons, &selected_ids);
        let can_export_pack = pack_scope.is_some();
        let mut actions = row()
            .flex_none()
            .flex_wrap()
            .gap(px(6.))
            .child(
                self.button(
                    cx,
                    "icons-rename",
                    self.tr("Rename…"),
                    Cmd::BeginLibraryEdit(Begin::RenameIcon),
                    Style::Normal,
                    n == 1,
                )
                .when(n != 1, |b| {
                    b.tooltip(super::symbols_grid::caption(
                        "Select exactly 1 icon to rename.".into(),
                        t,
                    ))
                }),
            )
            .child(
                self.button(
                    cx,
                    "icons-add-collection",
                    self.tr("Add to collection…"),
                    Cmd::BeginLibraryEdit(Begin::AddToCollection),
                    Style::Normal,
                    n > 0,
                )
                .when(n == 0, |b| {
                    b.tooltip(super::symbols_grid::caption(
                        "Select at least one icon first.".into(),
                        t,
                    ))
                }),
            )
            .child(
                self.button(
                    cx,
                    "icons-export-pack",
                    self.tr("Export .folderpack…"),
                    Cmd::ReviewPackExport(pack_scope.unwrap_or(pack_hub::ExportScope::Icons {
                        ids: Vec::new(),
                        name: "Selected icons".to_owned(),
                    })),
                    Style::Normal,
                    can_export_pack,
                )
                .when(!can_export_pack, |b| {
                    b.tooltip(super::symbols_grid::caption(
                        "Select at least one icon first.".into(),
                        t,
                    ))
                }),
            )
            .child(
                self.button(
                    cx,
                    "icons-export-png",
                    self.tr("Export PNG…"),
                    Cmd::ExportPngIds(selected_ids),
                    Style::Normal,
                    n > 0,
                )
                .when(n == 0, |b| {
                    b.tooltip(super::symbols_grid::caption(
                        "Select at least one icon first.".into(),
                        t,
                    ))
                }),
            )
            .child(
                self.button(
                    cx,
                    "icons-forget",
                    self.tr("Remove from My Icons…"),
                    Cmd::BeginLibraryEdit(Begin::ForgetIcons),
                    Style::Normal,
                    n > 0,
                )
                .when(n == 0, |b| {
                    b.tooltip(super::symbols_grid::caption(
                        "Select at least one icon first.".into(),
                        t,
                    ))
                }),
            );
        if collection.is_some() {
            actions = actions
                .child(
                    self.button(
                        cx,
                        "icons-move-collection",
                        self.tr("Move…"),
                        Cmd::BeginLibraryEdit(Begin::MoveToCollection),
                        Style::Normal,
                        n > 0 && lib.collections.len() > 1,
                    )
                    .when(n == 0 || lib.collections.len() <= 1, |b| {
                        b.tooltip(super::symbols_grid::caption(
                            if n == 0 {
                                "Select at least one icon first."
                            } else {
                                "Create another collection first."
                            }
                            .into(),
                            t,
                        ))
                    }),
                )
                .child(
                    self.button(
                        cx,
                        "icons-remove-membership",
                        self.tr("Remove from this collection…"),
                        Cmd::BeginLibraryEdit(Begin::RemoveFromCollection),
                        Style::Normal,
                        n > 0,
                    )
                    .when(n == 0, |b| {
                        b.tooltip(super::symbols_grid::caption(
                            "Select at least one icon first.".into(),
                            t,
                        ))
                    }),
                );
        }

        let toggle = selection_toggle(n, all_ids.len(), columns.saturating_mul(2).max(1), 250);
        let mut panel = column()
            .flex_none()
            .w_full()
            .p(px(11.))
            .gap(px(9.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(t.accent))
            .bg(rgb(t.surface))
            .child(
                row()
                    .flex_none()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(if n == 0 {
                        self.hint("Select icons below to organize them.")
                            .flex_none()
                            .into_any_element()
                    } else {
                        div()
                            .flex_none()
                            .px(px(9.))
                            .py(px(3.))
                            .rounded(px(7.))
                            .bg(rgb(t.tint))
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.accent))
                            .child(format!("{n} selected"))
                            .into_any_element()
                    })
                    .child(
                        row()
                            .flex_none()
                            .flex_wrap()
                            .gap(px(6.))
                            .when(toggle.show_select_visible, |el| {
                                el.child(
                                    self.button(
                                        cx,
                                        "library-select-visible",
                                        "Select visible",
                                        Cmd::SelectVisibleLibraryIds(all_ids.clone(), columns),
                                        Style::Normal,
                                        true,
                                    )
                                    .h(px(32.)),
                                )
                            })
                            .when(!all_ids.is_empty(), |el| {
                                el.child(
                                    self.button(
                                        cx,
                                        "library-select-toggle",
                                        toggle.label,
                                        if toggle.deselect {
                                            Cmd::ClearLibrarySelection
                                        } else {
                                            Cmd::SelectLibraryIds(all_ids.clone())
                                        },
                                        Style::Normal,
                                        true,
                                    )
                                    .h(px(32.)),
                                )
                            })
                            .child(
                                self.button(
                                    cx,
                                    "library-organize",
                                    self.tr("Done organizing"),
                                    Cmd::ToggleLibraryOrganize,
                                    Style::Primary,
                                    true,
                                )
                                .h(px(32.))
                                .aria_selected(true),
                            ),
                    ),
            )
            .child(actions);

        if let Some(i) = collection {
            panel = panel.child(self.divider()).child(
                row()
                    .flex_none()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(self.button(
                        cx,
                        "collection-edit",
                        self.tr("Edit this collection…"),
                        Cmd::BeginLibraryEdit(Begin::RenameCollection),
                        Style::Normal,
                        true,
                    ))
                    .child(self.button(
                        cx,
                        "collection-raise",
                        self.tr("Earlier"),
                        Cmd::BeginLibraryEdit(Begin::Reorder(true)),
                        Style::Normal,
                        i > 0,
                    ))
                    .child(self.button(
                        cx,
                        "collection-lower",
                        self.tr("Later"),
                        Cmd::BeginLibraryEdit(Begin::Reorder(false)),
                        Style::Normal,
                        i + 1 < lib.collections.len(),
                    ))
                    .child(self.button(
                        cx,
                        "collection-remove",
                        self.tr("Remove collection…"),
                        Cmd::BeginLibraryEdit(Begin::RemoveCollection),
                        Style::Normal,
                        true,
                    )),
            );
        }
        panel
    }

    pub(super) fn library_review_view(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let form = self.library_admin.review.as_ref()?;
        let t = self.theme;
        let can_confirm = self.reviewed_library_edit(cx).is_some();
        let mut content = column().gap(px(14.)).flex_none().w_full();
        let verb;
        let disabled_hint: Option<&'static str>;
        match form {
            Form::Name {
                title,
                name,
                description,
                ..
            } => {
                content = content
                    .child(heading(self.tr(title)).text_size(px(19.)))
                    .child(
                        column()
                            .gap(px(5.))
                            .child(label(self.tr("Name")))
                            .child(name.clone()),
                    )
                    .when_some(description.as_ref(), |el, description| {
                        el.child(
                            column()
                                .gap(px(5.))
                                .child(label(self.tr("Description (optional)")))
                                .child(description.clone()),
                        )
                    });
                verb = self.tr("Save");
                disabled_hint = (!can_confirm).then_some("Enter a valid name.");
            }
            Form::Collection {
                title,
                icons,
                from,
                destination,
                query,
                new_name,
            } => {
                let needle = query.read(cx).value().trim().to_lowercase();
                let available: Vec<&LibraryCollection> = self
                    .library
                    .collections
                    .iter()
                    .filter(|c| from.as_ref().is_none_or(|source| source.id != c.id))
                    .collect();
                let filtered: Vec<&LibraryCollection> = available
                    .iter()
                    .copied()
                    .filter(|c| needle.is_empty() || c.name.to_lowercase().contains(&needle))
                    .collect();
                let mut thumbs = row().gap(px(6.)).flex_wrap();
                for stamp in icons.iter().take(10) {
                    let pic = self
                        .library
                        .icons
                        .iter()
                        .find(|i| i.id == stamp.id)
                        .and_then(|i| {
                            self.library
                                .previews
                                .get(&format!("{}:{}", i.id, i.sha256))
                                .cloned()
                                .flatten()
                        });
                    let has_pic = pic.is_some();
                    let id = stamp.id.clone();
                    thumbs = thumbs.child(
                        div()
                            .id(format!("col-thumb-{id}"))
                            .relative()
                            .size(px(48.))
                            .flex_none()
                            .rounded(px(10.))
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.edge))
                            .flex()
                            .items_center()
                            .justify_center()
                            .tooltip(super::symbols_grid::caption(stamp.name.clone(), t))
                            .when_some(pic, |el, p| el.child(img(p).size(px(34.))))
                            .when(!has_pic, |el| el.child(glyph(Glyph::Photo, t.dim, 20.)))
                            .child(
                                self.action(
                                    cx,
                                    format!("exclude-col-icon-{id}"),
                                    format!("Exclude {}", stamp.name),
                                    Cmd::ExcludeCollectionIcon(id),
                                    true,
                                )
                                .absolute()
                                .top(px(-5.))
                                .right(px(-5.))
                                .size(px(18.))
                                .rounded_full()
                                .bg(rgb(t.panel))
                                .border_1()
                                .border_color(rgb(t.hover))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(glyph(
                                    Glyph::Close,
                                    t.ink,
                                    11.,
                                )),
                            ),
                    );
                }
                if icons.len() > 10 {
                    thumbs = thumbs.child(
                        self.hint(format!("+{} more", icons.len() - 10))
                            .text_size(px(12.)),
                    );
                }
                let mut collection_rows = column().gap(px(6.)).w_full();
                if available.is_empty() {
                    collection_rows = collection_rows.child(
                        self.hint(if from.is_some() {
                            "Create another collection first to move icons."
                        } else {
                            "No collections yet. Create one below."
                        })
                        .py(px(12.))
                        .text_center(),
                    );
                } else if filtered.is_empty() {
                    collection_rows = collection_rows.child(
                        self.hint("No matching collections.")
                            .py(px(12.))
                            .text_center(),
                    );
                }
                for collection in filtered {
                    let selected = destination.as_ref() == Some(&collection.id);
                    collection_rows = collection_rows.child(
                        self.action(
                            cx,
                            format!("library-to-{}", collection.id),
                            collection.name.clone(),
                            Cmd::LibraryDestination(collection.id.clone()),
                            true,
                        )
                        .w_full()
                        .h(px(40.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .rounded(px(10.))
                        .bg(rgb(if selected { t.tint } else { t.surface }))
                        .border_1()
                        .border_color(rgb(if selected { t.accent } else { t.edge }))
                        .aria_selected(selected)
                        .child(
                            row()
                                .flex_1()
                                .min_w_0()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .size(px(16.))
                                        .flex_none()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(rgb(if selected {
                                            t.accent
                                        } else {
                                            t.hover
                                        }))
                                        .when(selected, |el| {
                                            el.bg(rgb(t.accent)).child(glyph(
                                                Glyph::Check,
                                                t.primary_text,
                                                12.,
                                            ))
                                        }),
                                )
                                .child(label(&collection.name).truncate()),
                        )
                        .child(
                            self.hint(format!("{}", collection.icon_count))
                                .text_size(px(12.))
                                .flex_none(),
                        ),
                    );
                }
                content = content
                    .child(
                        column()
                            .gap(px(2.))
                            .child(heading(self.tr(title)).text_size(px(19.)))
                            .child(self.hint(format!(
                                "{} selected icon{} · Folder icons stay unchanged.",
                                icons.len(),
                                if icons.len() == 1 { "" } else { "s" }
                            ))),
                    )
                    .when(!icons.is_empty(), |el| el.child(thumbs))
                    .when(available.len() > 6, |el| el.child(query.clone()))
                    .child(grid_scrollbar::capped_viewport(
                        div()
                            .id("collection-modal-list")
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.ui_scrolls.collection_modal)
                            .child(collection_rows),
                        self.ui_scrolls.collection_modal.clone(),
                        "collection-modal-scrollbar",
                        px(220.).into(),
                        t,
                    ))
                    .when(from.is_none(), |el| {
                        el.child(
                            row()
                                .gap(px(8.))
                                .child(div().flex_1().min_w_0().child(new_name.clone()))
                                .child(
                                    self.button(
                                        cx,
                                        "modal-quick-create-collection",
                                        "+ New collection",
                                        Cmd::QuickCreateCollection,
                                        Style::Normal,
                                        !new_name.read(cx).value().trim().is_empty(),
                                    )
                                    .h(px(36.)),
                                ),
                        )
                    });
                verb = self.tr(if from.is_some() {
                    "Move selected icons"
                } else {
                    "Add selected icons"
                });
                disabled_hint = if icons.is_empty() {
                    Some("No icons left to add.")
                } else if destination.is_none() {
                    Some("Select a collection above.")
                } else {
                    None
                };
            }
            Form::Confirm { title, summary, .. } => {
                content = content
                    .child(heading(title).text_size(px(19.)))
                    .child(self.hint(summary).whitespace_normal());
                verb = self.tr("Remove");
                disabled_hint = None;
            }
        }
        let modal_shadow = gpui::BoxShadow {
            color: hsla(0., 0., 0., if t.dark { 0.58 } else { 0.20 }),
            offset: point(px(0.), px(14.)),
            blur_radius: px(38.),
            spread_radius: px(-4.),
            inset: false,
        };
        let card = column()
            .id("library-modal-card")
            .role(Role::Dialog)
            .aria_label("Organize My Icons")
            .a11y_synthetic_children(|builder| builder.parent_node().set_modal())
            .track_focus(&self.library_modal_focus)
            .occlude()
            .w(px(516.))
            .max_w(gpui::relative(0.92))
            .max_h(gpui::relative(0.84))
            .p(px(22.))
            .gap(px(16.))
            .rounded(px(16.))
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.edge))
            .shadow(vec![modal_shadow])
            .child(grid_scrollbar::viewport(
                div()
                    .id("library-modal-body")
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.ui_scrolls.library_modal)
                    .child(content),
                self.ui_scrolls.library_modal.clone(),
                "library-modal-scrollbar",
                t,
            ))
            .child(self.divider())
            .child(
                row()
                    .flex_none()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        self.hint(disabled_hint.unwrap_or(""))
                            .text_size(px(12.))
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(
                        row()
                            .flex_none()
                            .gap(px(8.))
                            .child(self.button(
                                cx,
                                "cancel-library-review",
                                self.tr("Cancel"),
                                Cmd::CancelLibraryReview,
                                Style::Ghost,
                                true,
                            ))
                            .child(self.button(
                                cx,
                                "confirm-library-review",
                                verb,
                                Cmd::ConfirmLibraryReview,
                                Style::Primary,
                                can_confirm,
                            )),
                    ),
            );
        Some(
            div()
                .id("library-modal-overlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., if t.dark { 0.50 } else { 0.28 }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, w, cx| {
                        this.command(Cmd::CancelLibraryReview, w, cx);
                    }),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                    if !event.is_held
                        && !event.keystroke.modifiers.modified()
                        && event.keystroke.key == "enter"
                        && !matches!(this.library_admin.review, Some(Form::Collection { .. }))
                        && this.reviewed_library_edit(cx).is_some()
                    {
                        this.command(Cmd::ConfirmLibraryReview, w, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(card),
        )
    }
}

#[cfg(test)]
mod saved_card_tests {
    use super::*;

    #[test]
    fn quick_actions_rename_or_toggle_the_clicked_icon_without_selecting_it() {
        for (favorite, verb, mark) in [
            (false, "Favorite", Glyph::Star),
            (true, "Unfavorite", Glyph::StarFilled),
        ] {
            let [(_, rename, pencil, target), (_, toggle, star, change)] =
                saved_card_actions("saved-id-not-row-number", favorite);
            assert_eq!((rename, pencil), ("Rename", Glyph::Pencil));
            assert!(matches!(target, Cmd::RenameSavedIcon(id) if id == "saved-id-not-row-number"));
            assert_eq!((toggle, star), (verb, mark));
            assert!(
                matches!(change, Cmd::Favorite(id, value) if id == "saved-id-not-row-number" && value != favorite)
            );
        }
    }

    #[test]
    fn organize_selection_toggle_flips_to_deselect_all_and_hides_redundant_visible() {
        assert_eq!(
            selection_toggle(0, 4, 4, 250),
            SelectionToggle {
                label: "Select all",
                deselect: false,
                show_select_visible: false,
            }
        );
        assert_eq!(
            selection_toggle(4, 4, 4, 250),
            SelectionToggle {
                label: "Deselect all",
                deselect: true,
                show_select_visible: false,
            }
        );
        assert_eq!(
            selection_toggle(12, 400, 20, 250),
            SelectionToggle {
                label: "Select first 250",
                deselect: false,
                show_select_visible: true,
            }
        );
        assert_eq!(
            selection_toggle(250, 400, 20, 250),
            SelectionToggle {
                label: "Deselect all",
                deselect: true,
                show_select_visible: false,
            }
        );
    }
}
