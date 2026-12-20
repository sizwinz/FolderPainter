use super::*;
use crate::library_admin::{Begin, Form};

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
        let enabled = self.busy.is_none();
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
                        cmd.clone(),
                        enabled,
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
                    .when(enabled, |el| el.hover(move |s| s.bg(rgb(t.soft))))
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
        let export_row = row()
            .flex_none()
            .flex_wrap()
            .gap(px(6.))
            .when_some(
                lib.icons.iter().find(
                    |icon| matches!(&self.choice, Choice::Saved { id, .. } if id == &icon.id),
                ),
                |el, icon| {
                    el.when(!a.selecting && icon.design_json.is_some(), |el| {
                        el.child(self.button(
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
                        ))
                    })
                    .child(self.button(
                        cx,
                        "export-selected-icon",
                        "Export selected…",
                        Cmd::ReviewPackExport(pack_hub::ExportScope::Icon {
                            id: icon.id.clone(),
                            name: icon.display_name.clone(),
                        }),
                        Style::Normal,
                        true,
                    ))
                },
            )
            .when_some(
                lib.collections
                    .iter()
                    .find(|c| matches!(&lib.filter, Filter::Collection(id) if id == &c.id)),
                |el, c| {
                    el.child(self.button(
                        cx,
                        "export-collection",
                        "Export collection…",
                        Cmd::ReviewPackExport(pack_hub::ExportScope::Collection {
                            id: c.id.clone(),
                            name: c.name.clone(),
                        }),
                        Style::Normal,
                        c.icon_count > 0,
                    ))
                },
            )
            .child(self.button(
                cx,
                "export-entire-library",
                "Export library…",
                Cmd::ReviewPackExport(pack_hub::ExportScope::Everything),
                Style::Normal,
                !lib.icons.is_empty(),
            ));

        if !a.selecting {
            return row()
                .flex_none()
                .justify_between()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    self.button(
                        cx,
                        "library-organize",
                        self.tr("Organize…"),
                        Cmd::ToggleLibraryOrganize,
                        Style::Normal,
                        true,
                    )
                    .aria_selected(false),
                )
                .child(export_row);
        }

        let mut actions = row()
            .flex_none()
            .flex_wrap()
            .gap(px(6.))
            .child(self.button(
                cx,
                "icons-rename",
                self.tr("Rename…"),
                Cmd::BeginLibraryEdit(Begin::RenameIcon),
                Style::Normal,
                n == 1,
            ))
            .child(self.button(
                cx,
                "icons-add-collection",
                self.tr("Add to collection…"),
                Cmd::BeginLibraryEdit(Begin::AddToCollection),
                Style::Normal,
                n > 0 && !lib.collections.is_empty(),
            ))
            .child(self.button(
                cx,
                "icons-forget",
                self.tr("Remove from My Icons…"),
                Cmd::BeginLibraryEdit(Begin::ForgetIcons),
                Style::Normal,
                n > 0,
            ));
        if collection.is_some() {
            actions = actions
                .child(self.button(
                    cx,
                    "icons-move-collection",
                    self.tr("Move…"),
                    Cmd::BeginLibraryEdit(Begin::MoveToCollection),
                    Style::Normal,
                    n > 0 && lib.collections.len() > 1,
                ))
                .child(self.button(
                    cx,
                    "icons-remove-membership",
                    self.tr("Remove from this collection…"),
                    Cmd::BeginLibraryEdit(Begin::RemoveFromCollection),
                    Style::Normal,
                    n > 0,
                ));
        }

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
                            .child(
                                self.button(
                                    cx,
                                    "library-select-visible",
                                    "Select visible",
                                    Cmd::SelectVisibleLibraryIds(all_ids.clone(), columns),
                                    Style::Normal,
                                    !all_ids.is_empty() && n < 250,
                                )
                                .h(px(32.)),
                            )
                            .child(
                                self.button(
                                    cx,
                                    "library-select-all",
                                    "Select all",
                                    Cmd::SelectLibraryIds(all_ids.clone()),
                                    Style::Normal,
                                    !all_ids.is_empty() && n < all_ids.len().min(250),
                                )
                                .h(px(32.)),
                            )
                            .child(
                                self.button(
                                    cx,
                                    "library-select-clear",
                                    "Clear",
                                    Cmd::ClearLibrarySelection,
                                    Style::Ghost,
                                    n > 0,
                                )
                                .h(px(32.)),
                            )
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

    pub(super) fn library_review_view(&self, cx: &Context<Self>) -> Option<Div> {
        let form = self.library_admin.review.as_ref()?;
        let mut body = column().gap(px(13.)).flex_none().p(px(22.));
        let verb;
        match form {
            Form::Name {
                title,
                name,
                description,
                ..
            } => {
                body = body
                    .child(heading(self.tr(title)))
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
            }
            Form::Collection {
                title,
                icons,
                from,
                destination,
            } => {
                body = body
                    .child(heading(self.tr(title)))
                    .child(self.hint(format!(
                        "{} selected. Folder icons and original files stay unchanged.",
                        icons.len()
                    )))
                    .child(
                        row().flex_wrap().children(
                            self.library
                                .collections
                                .iter()
                                .filter(|collection| {
                                    from.as_ref()
                                        .is_none_or(|source| source.id != collection.id)
                                })
                                .map(|collection| {
                                    let selected = destination.as_ref() == Some(&collection.id);
                                    self.button(
                                        cx,
                                        format!("library-to-{}", collection.id),
                                        &collection.name,
                                        Cmd::LibraryDestination(collection.id.clone()),
                                        if selected {
                                            Style::Active
                                        } else {
                                            Style::Ghost
                                        },
                                        true,
                                    )
                                    .aria_selected(selected)
                                }),
                        ),
                    );
                verb = self.tr(if from.is_some() {
                    "Move selected icons"
                } else {
                    "Add selected icons"
                });
            }
            Form::Confirm { title, summary, .. } => {
                body = body.child(heading(title)).child(self.hint(summary));
                verb = self.tr("Remove");
            }
        }
        Some(
            body.child(
                row()
                    .justify_end()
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
                        self.reviewed_library_edit(cx).is_some(),
                    )),
            ),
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
}
