use super::*;
use crate::library_admin::{Begin, CardEdit, Form};

impl Studio {
    pub(super) fn saved_icon_actions_button(
        &self,
        cx: &Context<Self>,
        id: &str,
        display_name: &str,
    ) -> Stateful<Div> {
        self.button(
            cx,
            format!("saved-options-{id}"),
            self.tr("Options"),
            Cmd::OpenIconActions(id.to_owned()),
            Style::Normal,
            true,
        )
        .h(px(24.))
        .max_w(px(60.))
        .px(px(3.))
        .overflow_hidden()
        .text_size(px(11.))
        .aria_label(format!("{}: {display_name}", self.tr("More options")))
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
                    el.child(self.button(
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
            Form::IconActions {
                icon,
                favorite,
                collection,
            } => {
                // No edit is committed by opening these options. Rename and both
                // removal scopes use the same reviewed, identity-checked edits as Organize.
                return Some(
                    body.child(heading(&icon.name))
                        .child(
                            row()
                                .flex_wrap()
                                .child(self.button(
                                    cx,
                                    "card-rename",
                                    self.tr("Rename…"),
                                    Cmd::CardLibraryEdit(CardEdit::Rename),
                                    Style::Normal,
                                    true,
                                ))
                                .child(self.button(
                                    cx,
                                    "card-favorite",
                                    self.tr(if *favorite { "Unfavorite" } else { "Favorite" }),
                                    Cmd::Favorite(icon.id.clone(), !*favorite),
                                    Style::Normal,
                                    true,
                                ))
                                .when(collection.is_some(), |el| {
                                    el.child(self.button(
                                        cx,
                                        "card-remove-membership",
                                        self.tr("Remove from this collection…"),
                                        Cmd::CardLibraryEdit(CardEdit::RemoveMembership),
                                        Style::Normal,
                                        true,
                                    ))
                                })
                                .child(self.button(
                                    cx,
                                    "card-delete",
                                    self.tr("Remove from My Icons…"),
                                    Cmd::CardLibraryEdit(CardEdit::Forget),
                                    Style::Normal,
                                    true,
                                )),
                        )
                        .child(row().child(self.button(
                            cx,
                            "card-back",
                            self.tr("Back to My Icons"),
                            Cmd::CancelLibraryReview,
                            Style::Ghost,
                            true,
                        ))),
                );
            }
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
